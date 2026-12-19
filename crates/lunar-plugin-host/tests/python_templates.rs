#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use lunar_plugin_host::manifest::{DiscoveredPlugin, PluginManifest};
use lunar_plugin_host::process::{self, PluginProcess};
use lunar_plugin_host::rpc::{Message, Response};
use serde_json::{Value, json};
use tempfile::TempDir;

const TEMPLATES: &[&str] = &["merhaba-python", "pil-gunlugu", "eve-uzaklik"];

fn template_dir(id: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("sdk")
        .join("python")
        .join("examples")
        .join(id)
}

fn host_python_name() -> &'static str {
    if cfg!(windows) { "python" } else { "python3" }
}

fn host_python_available() -> bool {
    let works = |cmd: &str| {
        std::process::Command::new(cmd)
            .arg("--version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    };
    // The host prefers the `py` launcher on Windows (see process::resolve_command).
    (cfg!(windows) && works("py")) || works(host_python_name())
}

#[test]
fn templates_have_valid_manifests_and_telemetry_read_only() {
    for id in TEMPLATES {
        let dir = template_dir(id);
        let manifest_path = dir.join("plugin.toml");
        let manifest = PluginManifest::load_file(&manifest_path)
            .unwrap_or_else(|e| panic!("failed to load {manifest_path:?}: {e}"));

        assert_eq!(manifest.plugin.id, *id);
        assert_eq!(
            manifest.effective_permissions(),
            vec!["telemetry_read".to_string()],
            "template {id} must request only telemetry_read"
        );
        let entrypoint = manifest
            .entrypoint
            .as_ref()
            .expect("entrypoint must be present");
        assert_eq!(entrypoint.main_py.as_deref(), Some("main.py"));
        assert!(dir.join("main.py").is_file(), "main.py missing for {id}");
    }
}

async fn run_template_smoke(id: &str, expected_notify_substr: &str, events: Vec<Value>) {
    if !host_python_available() {
        println!("python not found, skipping {id}");
        return;
    }

    let dir = template_dir(id);
    let manifest = PluginManifest::load_file(dir.join("plugin.toml")).expect("load manifest");
    let discovered = DiscoveredPlugin {
        manifest,
        path: dir.clone(),
    };

    let (cmd, args) = process::resolve_command(&discovered).expect("resolve python command");
    let mut proc = PluginProcess::spawn(&cmd, &args, &dir)
        .await
        .expect("spawn python plugin");

    let mut incoming = proc.take_incoming().expect("take incoming");
    let notifies: Arc<Mutex<Vec<(String, String)>>> = Arc::new(Mutex::new(Vec::new()));
    let subscribes: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));

    let (reply_tx, mut reply_rx) = tokio::sync::mpsc::unbounded_channel::<Response>();
    let notifies_c = Arc::clone(&notifies);
    let subscribes_c = Arc::clone(&subscribes);

    let reader_task = tokio::spawn(async move {
        while let Some(msg) = incoming.recv().await {
            match msg {
                Message::Request(req) => {
                    if req.method == "bus.subscribe" {
                        subscribes_c.lock().unwrap().push(req.params.clone());
                        let _ = reply_tx.send(Response::ok(
                            req.id,
                            json!({ "subscribed": true, "topic": "telemetry" }),
                        ));
                    } else {
                        let _ = reply_tx.send(Response::err(req.id, -32601, "method not found"));
                    }
                }
                Message::Notification(notif) => {
                    if notif.method == "ui.notify" {
                        let level = notif
                            .params
                            .get("level")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        let text = notif
                            .params
                            .get("text")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        notifies_c.lock().unwrap().push((level, text));
                    }
                }
                Message::Response(_) => {}
            }
        }
    });

    let tmp = TempDir::new().expect("temp data dir");
    let init_params = json!({
        "core_api": "1",
        "plugin_id": id,
        "granted_permissions": ["telemetry_read"],
        "dependencies": {},
        "data_dir": tmp.path().to_string_lossy().to_string(),
        "lang": "tr"
    });

    let init_res = proc
        .request("initialize", init_params, Duration::from_secs(5))
        .await
        .expect("initialize response");
    assert!(init_res.is_object(), "initialize result must be object");

    proc.notify("start", json!({})).await.expect("send start");

    // Answer the bus.subscribe request sent from on_start so the plugin proceeds.
    let sub_reply = tokio::time::timeout(Duration::from_secs(5), reply_rx.recv())
        .await
        .expect("wait for bus.subscribe")
        .expect("bus.subscribe reply");
    proc.respond(sub_reply).await.expect("respond subscribe");

    let pong = proc
        .request("ping", json!({}), Duration::from_secs(5))
        .await
        .expect("ping response");
    assert_eq!(pong, json!("pong"));

    for data in events {
        proc.notify("bus.event", json!({ "topic": "telemetry", "data": data }))
            .await
            .expect("send bus.event");
    }

    tokio::time::sleep(Duration::from_millis(300)).await;

    let subs = subscribes.lock().unwrap().clone();
    assert!(
        subs.iter()
            .any(|p| p.get("topic").and_then(Value::as_str) == Some("telemetry")),
        "{id} did not subscribe to telemetry; got {subs:?}"
    );

    let notes = notifies.lock().unwrap().clone();
    assert!(
        notes
            .iter()
            .any(|(_, text)| text.contains(expected_notify_substr)),
        "{id} expected notify containing '{expected_notify_substr}', got {notes:?}, stderr: {:?}",
        proc.stderr_tail()
    );

    proc.shutdown(Duration::from_secs(3)).await;
    assert!(
        proc.try_exit_status().is_some(),
        "{id} should exit cleanly on shutdown"
    );
    drop(reply_rx);
    reader_task.abort();
}

#[tokio::test]
async fn merhaba_python_template_runs() {
    let events = vec![
        json!({ "connected": true, "armed": false, "mode": "LOITER" }),
        json!({ "connected": true, "armed": true, "mode": "GUIDED" }),
    ];
    run_template_smoke("merhaba-python", "Arm edildi", events).await;
}

#[tokio::test]
async fn pil_gunlugu_template_runs() {
    let events = vec![
        json!({
            "connected": true,
            "armed": false,
            "battery_voltage": 16.0,
            "battery_current": 0.5,
            "battery_percent": 90,
            "alt": 0.0
        }),
        json!({
            "connected": true,
            "armed": true,
            "battery_voltage": 12.0,
            "battery_current": 10.0,
            "battery_percent": 50,
            "alt": 12.5
        }),
    ];
    run_template_smoke("pil-gunlugu", "Düşük hücre", events).await;
}

#[tokio::test]
async fn eve_uzaklik_template_runs() {
    let events = vec![
        json!({ "connected": true, "armed": false, "dist_home_m": 10.0 }),
        json!({ "connected": true, "armed": true, "dist_home_m": 450.0 }),
    ];
    run_template_smoke("eve-uzaklik", "Evden uzaklık", events).await;
}

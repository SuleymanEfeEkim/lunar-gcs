use std::io::{BufRead, Write};
use std::time::Duration;

use serde_json::{Value, json};

fn main() {
    eprintln!("echo plugin started");
    let _ = std::io::stderr().flush();

    let stdin = std::io::stdin();
    let stdout = std::io::stdout();

    for line in stdin.lock().lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => break,
        };

        if line.trim().is_empty() {
            continue;
        }

        let val: Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(_) => continue,
        };

        let id = match val.get("id") {
            Some(id) => id.clone(),
            None => continue,
        };

        let method = match val.get("method").and_then(|m| m.as_str()) {
            Some(m) => m,
            None => continue,
        };

        let params = val.get("params").cloned().unwrap_or(Value::Null);

        let resp = match method {
            "initialize" => json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "provides": [],
                    "topics": []
                }
            }),
            "ping" => json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": "pong"
            }),
            "echo" => json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": params
            }),
            "slow" => {
                std::thread::sleep(Duration::from_secs(3));
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": "late"
                })
            }
            "shutdown" => {
                let resp = json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": Value::Null
                });
                let mut out = stdout.lock();
                let _ = writeln!(out, "{resp}");
                let _ = out.flush();
                std::process::exit(0);
            }
            _ => json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": {
                    "code": -32601,
                    "message": "Method not found"
                }
            }),
        };

        let mut out = stdout.lock();
        let _ = writeln!(out, "{resp}");
        let _ = out.flush();
    }
}

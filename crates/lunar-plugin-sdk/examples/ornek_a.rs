//! Example plugin `ornek-a` implementation using `lunar-plugin-sdk`.

use lunar_plugin_sdk::{HostHandle, InitContext, InitResult, METHOD_NOT_FOUND, Plugin, run};
use serde_json::{Value, json};

struct OrnekAPlugin;

impl Plugin for OrnekAPlugin {
    fn initialize(&mut self, _ctx: &InitContext) -> Result<InitResult, String> {
        Ok(InitResult {
            provides: vec!["demo-source".to_string()],
            topics: vec![],
        })
    }

    fn start(&mut self, host: &HostHandle) {
        host.notify_ui("info", "Örnek eklenti A çalışıyor");
    }

    fn on_request(
        &mut self,
        method: &str,
        _params: &Value,
        _host: &HostHandle,
    ) -> Result<Value, (i64, String)> {
        match method {
            "demo.hello" => Ok(json!({ "mesaj": "merhaba" })),
            _ => Err((METHOD_NOT_FOUND, format!("method not found: {method}"))),
        }
    }
}

fn main() -> std::process::ExitCode {
    run(OrnekAPlugin)
}

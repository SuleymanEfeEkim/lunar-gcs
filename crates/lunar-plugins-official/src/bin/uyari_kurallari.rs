use std::process::ExitCode;

use lunar_plugin_sdk::run;
use lunar_plugins_official::alert_rules::AlertRulesPlugin;

fn main() -> ExitCode {
    run(AlertRulesPlugin::new())
}

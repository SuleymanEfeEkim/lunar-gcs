use std::process::ExitCode;

use lunar_plugin_sdk::run;
use lunar_plugins_official::recorder::RecorderPlugin;

fn main() -> ExitCode {
    run(RecorderPlugin::new())
}

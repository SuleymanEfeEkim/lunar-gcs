use std::process::ExitCode;

use lunar_plugin_sdk::run;
use lunar_plugins_official::logbook::LogbookPlugin;

fn main() -> ExitCode {
    run(LogbookPlugin::new())
}

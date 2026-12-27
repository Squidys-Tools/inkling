use clap::Parser;
use inkling_companion::{CompanionCli, launch_inkling};
use std::process::ExitCode;

fn main() -> ExitCode {
    inkling_core::logging::init_tracing(false);
    let cli = CompanionCli::parse();
    if cli.tray {
        tracing::info!(library = %cli.library_directory.display(), "companion tray mode ready");
        return ExitCode::SUCCESS;
    }
    match launch_inkling(&cli) {
        Ok(pid) => {
            tracing::info!(pid, library = %cli.library_directory.display(), "launched inkling");
            ExitCode::SUCCESS
        }
        Err(err) => {
            tracing::error!(error = %err, "companion failed");
            ExitCode::FAILURE
        }
    }
}

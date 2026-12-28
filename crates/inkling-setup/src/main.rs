use clap::Parser;
use inkling_setup::{SetupCli, SetupCommand, pack_bundle, read_payload};
use std::fs::File;
use std::process::ExitCode;

fn main() -> ExitCode {
    inkling_core::logging::init_tracing(false);
    let cli = SetupCli::parse();
    match cli.command {
        SetupCommand::Inspect { binary } => match File::open(&binary)
            .and_then(|mut f| read_payload(&mut f).map_err(std::io::Error::other))
        {
            Ok(payload) => {
                tracing::info!(
                    html_len = payload.html.len(),
                    nsis_offset = payload.nsis_offset,
                    nsis_len = payload.nsis_len,
                    installed_bytes = payload.installed_bytes,
                    "valid INKSETUP payload"
                );
                ExitCode::SUCCESS
            }
            Err(err) => {
                tracing::error!(error = %err, "inspect failed");
                ExitCode::FAILURE
            }
        },
        SetupCommand::Pack {
            stub,
            html,
            nsis,
            installed_bytes,
            output,
        } => match pack_bundle(&stub, &html, &nsis, installed_bytes, &output) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                tracing::error!(error = %err, "pack failed");
                ExitCode::FAILURE
            }
        },
    }
}

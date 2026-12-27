use clap::Parser;
use inkling_setup::{SetupCli, SetupCommand, read_payload, write_payload};
use std::fs::{self, File};
use std::io::Write;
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
        } => {
            let result = (|| -> Result<(), Box<dyn std::error::Error>> {
                let stub_bytes = fs::read(&stub)?;
                let html_bytes = fs::read(&html)?;
                let nsis_bytes = fs::read(&nsis)?;
                let mut out = File::create(&output)?;
                out.write_all(&stub_bytes)?;
                write_payload(&mut out, &html_bytes, &nsis_bytes, installed_bytes)?;
                Ok(())
            })();
            match result {
                Ok(()) => ExitCode::SUCCESS,
                Err(err) => {
                    tracing::error!(error = %err, "pack failed");
                    ExitCode::FAILURE
                }
            }
        }
    }
}

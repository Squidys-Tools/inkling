use clap::Parser;
use inkling_installer::{InstallerCli, InstallerCommand, atomic_swap, recover_swap};
use std::process::ExitCode;

fn main() -> ExitCode {
    inkling_core::logging::init_tracing(false);
    let cli = InstallerCli::parse();
    let result = match cli.command {
        InstallerCommand::Apply { root, staged } => atomic_swap(&root, &staged),
        InstallerCommand::Recover { root } => recover_swap(&root).map(|restored| {
            if restored {
                tracing::info!(root = %root.display(), "recovered interrupted install");
            }
        }),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            tracing::error!(error = %err, "installer command failed");
            ExitCode::FAILURE
        }
    }
}

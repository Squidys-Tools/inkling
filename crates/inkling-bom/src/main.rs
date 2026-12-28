use inkling_bom::{generate_workspace_bom, write_bom_json};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Debug, PartialEq, Eq)]
struct CliArgs {
    workspace: PathBuf,
    output: PathBuf,
    show_help: bool,
}

fn parse_args<I>(mut args: I) -> Result<CliArgs, String>
where
    I: Iterator<Item = String>,
{
    let _program = args.next();
    let mut workspace = PathBuf::from(".");
    let mut output = PathBuf::from("bom.json");
    let mut show_help = false;

    while let Some(flag) = args.next() {
        match flag.as_str() {
            "-h" | "--help" => show_help = true,
            "--workspace" | "-w" => {
                let value = args
                    .next()
                    .ok_or_else(|| "missing value for --workspace".to_owned())?;
                workspace = PathBuf::from(value);
            }
            "--output" | "-o" => {
                let value = args
                    .next()
                    .ok_or_else(|| "missing value for --output".to_owned())?;
                output = PathBuf::from(value);
            }
            other => return Err(format!("unrecognized argument `{other}`")),
        }
    }

    Ok(CliArgs {
        workspace,
        output,
        show_help,
    })
}

fn main() -> ExitCode {
    let parsed = match parse_args(std::env::args()) {
        Ok(args) => args,
        Err(err) => {
            eprintln!("error: {err}");
            return ExitCode::FAILURE;
        }
    };

    if parsed.show_help {
        println!("Usage: inkling-bom [--workspace <DIR>] [--output <FILE>]");
        return ExitCode::SUCCESS;
    }

    match generate_workspace_bom(&parsed.workspace)
        .and_then(|doc| write_bom_json(&doc, &parsed.output).map(|()| doc.components.len()))
    {
        Ok(count) => {
            println!(
                "wrote {} BOM components to {}",
                count,
                parsed.output.display()
            );
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("error generating BOM: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cli_flags_and_rejects_unknown_arguments() {
        let defaults = parse_args(["inkling-bom".to_owned()].into_iter()).expect("defaults");
        assert_eq!(defaults.workspace, PathBuf::from("."));
        assert_eq!(defaults.output, PathBuf::from("bom.json"));
        assert!(!defaults.show_help);

        let custom = parse_args(
            [
                "inkling-bom".to_owned(),
                "--workspace".to_owned(),
                "/repo".to_owned(),
                "--output".to_owned(),
                "/tmp/out.json".to_owned(),
            ]
            .into_iter(),
        )
        .expect("custom");
        assert_eq!(custom.workspace, PathBuf::from("/repo"));
        assert_eq!(custom.output, PathBuf::from("/tmp/out.json"));

        assert!(parse_args(["inkling-bom".to_owned(), "--bogus".to_owned()].into_iter()).is_err());
        assert!(parse_args(["inkling-bom".to_owned(), "--output".to_owned()].into_iter()).is_err());
    }
}

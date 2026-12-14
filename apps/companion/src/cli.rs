use std::ffi::{OsStr, OsString};
use std::fmt;
use std::path::PathBuf;

pub struct CliOptions {
    pub library_directory: PathBuf,
    pub inkling_executable: OsString,
    pub wake: bool,
}

pub enum CliParse {
    Run(CliOptions),
    Help,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliError(String);

impl fmt::Display for CliError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for CliError {}

pub fn usage() -> &'static str {
    "Usage: inkling-companion --library-directory <dir> [--inkling-executable <path>] [--no-wake]"
}

pub fn parse_args(args: impl IntoIterator<Item = OsString>) -> Result<CliParse, CliError> {
    let mut library_directory = None;
    let mut inkling_executable = OsString::from("inkling");
    let mut wake = true;
    let mut arguments = args.into_iter();
    while let Some(argument) = arguments.next() {
        if argument == "--help" || argument == "-h" {
            return Ok(CliParse::Help);
        }
        if argument == "--no-wake" {
            wake = false;
            continue;
        }
        if argument == "--library-directory" {
            let Some(value) = arguments.next() else {
                return Err(CliError(
                    "--library-directory needs a directory".to_string(),
                ));
            };
            library_directory = Some(PathBuf::from(value));
            continue;
        }
        if argument == "--inkling-executable" {
            let Some(value) = arguments.next() else {
                return Err(CliError("--inkling-executable needs a path".to_string()));
            };
            inkling_executable = value;
            continue;
        }
        if let Some(value) = equals_value(&argument, "--library-directory") {
            library_directory = Some(PathBuf::from(value));
            continue;
        }
        if let Some(value) = equals_value(&argument, "--inkling-executable") {
            inkling_executable = value;
            continue;
        }
        return Err(CliError(format!(
            "unknown argument `{}`",
            argument.to_string_lossy()
        )));
    }
    let Some(library_directory) = library_directory else {
        return Err(CliError(
            "--library-directory is required; the companion never guesses it".to_string(),
        ));
    };
    Ok(CliParse::Run(CliOptions {
        library_directory,
        inkling_executable,
        wake,
    }))
}

fn equals_value(argument: &OsStr, name: &str) -> Option<OsString> {
    let text = argument.to_str()?;
    text.strip_prefix(&format!("{name}="))
        .filter(|value| !value.is_empty())
        .map(OsString::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(arguments: &[&str]) -> Result<CliParse, CliError> {
        parse_args(arguments.iter().map(OsString::from))
    }

    #[test]
    fn the_library_directory_is_required_and_never_guessed() {
        assert!(parse(&[]).is_err());
        assert!(parse(&["--no-wake"]).is_err());
    }

    #[test]
    fn explicit_arguments_form_the_smallest_configuration_surface() {
        let CliParse::Run(options) = parse(&[
            "--library-directory",
            "library",
            "--inkling-executable",
            "inkling-binary",
        ])
        .unwrap() else {
            panic!("expected run options");
        };
        assert_eq!(options.library_directory, PathBuf::from("library"));
        assert_eq!(options.inkling_executable, OsString::from("inkling-binary"));
        assert!(options.wake);

        let CliParse::Run(options) = parse(&[
            "--library-directory=library",
            "--inkling-executable=inkling-binary",
            "--no-wake",
        ])
        .unwrap() else {
            panic!("expected run options");
        };
        assert!(!options.wake);
    }

    #[test]
    fn unknown_arguments_and_missing_values_are_errors() {
        assert!(parse(&["--library-directory"]).is_err());
        assert!(parse(&["--library-directory", "library", "extra"]).is_err());
        assert!(parse(&["--wake"]).is_err());
    }
}

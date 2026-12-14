use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub trait InklingLauncher: Send + Sync {
    fn launch(&self, import_inbox: bool) -> io::Result<()>;
}

pub struct CommandInklingLauncher {
    executable: OsString,
    library_directory: PathBuf,
}

impl CommandInklingLauncher {
    pub fn new(executable: impl Into<OsString>, library_directory: impl Into<PathBuf>) -> Self {
        Self {
            executable: executable.into(),
            library_directory: library_directory.into(),
        }
    }
}

impl InklingLauncher for CommandInklingLauncher {
    fn launch(&self, import_inbox: bool) -> io::Result<()> {
        Command::new(&self.executable)
            .args(inkling_args(&self.library_directory, import_inbox))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(|_| ())
    }
}

pub fn inkling_args(library_directory: &Path, import_inbox: bool) -> Vec<OsString> {
    let mut args = vec![user_data_argument(library_directory)];
    if import_inbox {
        args.push(OsString::from("--import-inbox"));
    }
    args
}

fn user_data_argument(library_directory: &Path) -> OsString {
    let mut argument = OsString::from("--user-data-dir=");
    argument.push(OsStr::new(library_directory.as_os_str()));
    argument
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn inkling_is_started_against_the_same_library() {
        let args = inkling_args(Path::new("scratch-library"), true);
        assert_eq!(args[0], OsString::from("--user-data-dir=scratch-library"));
        assert_eq!(args[1], OsString::from("--import-inbox"));
        assert_eq!(args.len(), 2);

        let args = inkling_args(Path::new("scratch-library"), false);
        assert_eq!(
            args,
            vec![OsString::from("--user-data-dir=scratch-library")]
        );
    }

    struct RecordingLauncher {
        calls: Mutex<Vec<bool>>,
    }

    impl InklingLauncher for RecordingLauncher {
        fn launch(&self, import_inbox: bool) -> io::Result<()> {
            self.calls.lock().unwrap().push(import_inbox);
            Ok(())
        }
    }

    #[test]
    fn launchers_distinguish_opening_from_inbox_imports() {
        let launcher = RecordingLauncher {
            calls: Mutex::new(Vec::new()),
        };
        launcher.launch(false).unwrap();
        launcher.launch(true).unwrap();
        assert_eq!(*launcher.calls.lock().unwrap(), vec![false, true]);
    }
}

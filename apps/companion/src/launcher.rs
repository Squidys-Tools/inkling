use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread;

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
        spawn_and_reap(
            Command::new(&self.executable)
                .args(inkling_args(&self.library_directory, import_inbox))
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null()),
        )
    }
}

fn spawn_and_reap(command: &mut Command) -> io::Result<()> {
    let (child_sender, child_receiver) = mpsc::channel::<Child>();
    thread::Builder::new()
        .name("inkling-child-reaper".to_string())
        .spawn(move || {
            let Ok(mut child) = child_receiver.recv() else {
                return;
            };
            loop {
                match child.wait() {
                    Ok(_) => break,
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                    Err(error) => {
                        eprintln!(
                            "inkling companion: an inkling child could not be reaped: {error}"
                        );
                        break;
                    }
                }
            }
        })?;
    let child = command.spawn()?;
    // The reaper owns the receiver, so this send cannot be refused.
    let _ = child_sender.send(child);
    Ok(())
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
    #[cfg(target_os = "linux")]
    use std::time::Duration;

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

    #[cfg(target_os = "linux")]
    fn shell_single_quote(path: &Path) -> String {
        format!("'{}'", path.to_string_lossy().replace('\'', "'\\''"))
    }

    #[cfg(target_os = "linux")]
    fn wait_for_pid(path: &Path) -> u32 {
        let deadline = std::time::Instant::now() + Duration::from_secs(1);
        loop {
            if let Ok(text) = std::fs::read_to_string(path) {
                if let Ok(pid) = text.trim().parse() {
                    return pid;
                }
            }
            assert!(
                std::time::Instant::now() < deadline,
                "the test child did not write its pid"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[cfg(target_os = "linux")]
    fn wait_for_reap(pid: u32) -> bool {
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        let proc_entry = PathBuf::from(format!("/proc/{pid}"));
        while std::time::Instant::now() < deadline {
            if !proc_entry.exists() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn launched_children_are_reaped_without_blocking_the_launcher() {
        use std::os::unix::fs::PermissionsExt;
        use std::time::{Duration, Instant};

        let directory = std::env::temp_dir().join(format!(
            "inkling-companion-reaper-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let pid_file = directory.join("child-pid");
        let script = directory.join("inkling-test-child");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\necho $$ > {}\nexec sleep 30\n",
                shell_single_quote(&pid_file)
            ),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();

        let launcher = CommandInklingLauncher::new(script.as_os_str(), directory.clone());
        let started = Instant::now();
        launcher.launch(false).unwrap();
        let launch_elapsed = started.elapsed();
        let pid = wait_for_pid(&pid_file);
        let launch_was_prompt = launch_elapsed < Duration::from_secs(1);
        let _ = Command::new("kill").arg(pid.to_string()).status();
        let reaped = wait_for_reap(pid);
        let _ = std::fs::remove_dir_all(&directory);

        assert!(
            launch_was_prompt,
            "launch took {launch_elapsed:?} for a long-running child"
        );
        assert!(reaped, "child {pid} still has a /proc entry after exiting");
    }
}

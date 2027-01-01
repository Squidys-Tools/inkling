//! Puts a verified download in place of the copy of inkling that is running.
//!
//! The files are swapped while the app runs, and the new version is started once the
//! old one has exited. See [`crate::nsis`] for how that works on Windows, which will
//! not overwrite a running program. An MSI runs as inkling exits.

use crate::model::UpdateError;
use crate::nsis;
use crate::platform::Package;
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The installed copy an update replaces.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum InstallTarget {
    /// The `.AppImage` file.
    AppImage(PathBuf),
    /// The `Inkling.app` directory.
    MacApp(PathBuf),
    /// The `inkling-app.exe` the Windows installer put in place.
    Nsis(PathBuf),
    Msi,
}

/// A program to start as inkling exits: the new version, or an MSI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AfterExit {
    pub(crate) program: PathBuf,
    pub(crate) args: Vec<OsString>,
}

impl AfterExit {
    pub(crate) fn spawn(&self) -> std::io::Result<()> {
        Command::new(&self.program)
            .args(&self.args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(drop)
    }
}

impl InstallTarget {
    /// Works out which installed copy `exe` belongs to, or `None` for a build that
    /// cannot replace itself (a portable archive, or one run from the source tree).
    ///
    /// An `AppImage` terminal or editor hands `APPIMAGE` down to everything it starts,
    /// so the executable must also sit inside that image's mount (`appdir`): otherwise
    /// an update would overwrite someone else's program.
    #[must_use]
    pub fn detect(
        package: Option<Package>,
        exe: &Path,
        appimage: Option<&Path>,
        appdir: Option<&Path>,
    ) -> Option<Self> {
        match package? {
            Package::AppImage => {
                let inside = appdir.is_some_and(|dir| exe.starts_with(dir));
                appimage
                    .filter(|_| inside)
                    .map(|path| Self::AppImage(path.to_path_buf()))
            }
            Package::MacApp => {
                let macos = exe.parent()?;
                let contents = macos.parent()?;
                let bundle = contents.parent()?;
                (macos.ends_with("Contents/MacOS")
                    && bundle.extension().is_some_and(|ext| ext == "app"))
                .then(|| Self::MacApp(bundle.to_path_buf()))
            }
            Package::Nsis => nsis::installed(exe).then(|| Self::Nsis(exe.to_path_buf())),
            Package::Msi => Some(Self::Msi),
        }
    }

    #[must_use]
    pub const fn package(&self) -> Package {
        match self {
            Self::AppImage(_) => Package::AppImage,
            Self::MacApp(_) => Package::MacApp,
            Self::Nsis(_) => Package::Nsis,
            Self::Msi => Package::Msi,
        }
    }

    /// Installs `staged`, which the caller has already verified, and returns what to
    /// start as inkling exits. `relaunch` asks for inkling to open again, with the
    /// arguments it was given.
    pub(crate) fn apply(
        &self,
        staged: &Path,
        relaunch: bool,
    ) -> Result<Option<AfterExit>, UpdateError> {
        let given = || std::env::args_os().skip(1);
        match self {
            Self::AppImage(current) => {
                replace_appimage(current, staged).map_err(|err| cannot_replace(current, &err))?;
                Ok(relaunch.then(|| AfterExit {
                    program: current.clone(),
                    args: given().collect(),
                }))
            }
            Self::MacApp(bundle) => {
                replace_mac_app(bundle, staged)?;
                // `open -n` starts it through LaunchServices, as a double click would.
                Ok(relaunch.then(|| AfterExit {
                    program: PathBuf::from("/usr/bin/open"),
                    args: ["-n".into(), bundle.into(), "--args".into()]
                        .into_iter()
                        .chain(given())
                        .collect(),
                }))
            }
            Self::Nsis(exe) => {
                nsis::install(exe, |dir| nsis::run_silently(staged, dir))?;
                Ok(relaunch.then(|| AfterExit {
                    program: exe.clone(),
                    args: given().collect(),
                }))
            }
            // Passive on quit too: a silent MSI cannot ask for the elevation it needs.
            Self::Msi => {
                let mut args: Vec<OsString> = vec!["/i".into(), staged.into(), "/passive".into()];
                if relaunch {
                    args.push("AUTOLAUNCHAPP=True".into());
                }
                Ok(Some(AfterExit {
                    program: PathBuf::from("msiexec.exe"),
                    args,
                }))
            }
        }
    }
}

fn cannot_replace(current: &Path, err: &std::io::Error) -> UpdateError {
    UpdateError::Install(format!(
        "inkling couldn't replace {}: {err}. Move it somewhere you can write to, or install the new version by hand.",
        current.display()
    ))
}

/// Copies beside the running image and renames over it, so a failure part way leaves
/// the old version whole.
fn replace_appimage(current: &Path, staged: &Path) -> std::io::Result<()> {
    let file_name = current.file_name().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "AppImage path has no filename",
        )
    })?;
    let mut name = OsString::from(".");
    name.push(file_name);
    name.push(format!(".{}.update", std::process::id()));
    let next = current.with_file_name(name);
    let replaced = fs::copy(staged, &next)
        .and_then(|_| make_executable(&next))
        .and_then(|()| fs::rename(&next, current));
    if replaced.is_err() {
        let _ = fs::remove_file(&next);
    }
    replaced
}

#[cfg(unix)]
fn make_executable(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))
}

#[cfg(not(unix))]
fn make_executable(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

/// Unpacks the new bundle beside the old one and swaps them, putting the old one back
/// if the swap fails.
fn replace_mac_app(bundle: &Path, staged: &Path) -> Result<(), UpdateError> {
    let shown = bundle.to_string_lossy();
    // A disk image, or the read-only copy macOS runs a quarantined download from.
    if shown.starts_with("/Volumes/") || shown.contains("/AppTranslocation/") {
        return Err(UpdateError::Install(
            "Move inkling to your Applications folder, open it from there, and update again."
                .to_owned(),
        ));
    }
    let parent = bundle.parent().unwrap_or_else(|| Path::new("/"));
    let work = parent.join(format!(".inkling-update-{}", std::process::id()));
    let _ = fs::remove_dir_all(&work);
    fs::create_dir(&work).map_err(|err| cannot_replace(bundle, &err))?;
    let swapped = unpack_and_swap(bundle, staged, &work);
    let _ = fs::remove_dir_all(&work);
    swapped
}

fn unpack_and_swap(bundle: &Path, staged: &Path, work: &Path) -> Result<(), UpdateError> {
    let unpacked = work.join("new");
    fs::create_dir(&unpacked)?;
    // The system tar keeps the symlinks and permissions the code signature covers.
    let tar_bin = if cfg!(target_os = "macos") {
        "/usr/bin/tar"
    } else {
        "tar"
    };
    let output = Command::new(tar_bin)
        .arg("-xzf")
        .arg(staged)
        .arg("-C")
        .arg(&unpacked)
        .stdin(Stdio::null())
        .output()?;
    if !output.status.success() {
        return Err(UpdateError::Install(
            "The download could not be unpacked as a macOS app archive.".to_owned(),
        ));
    }
    let next = fs::read_dir(&unpacked)?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| path.extension().is_some_and(|ext| ext == "app"))
        .filter(|path| path.join("Contents/MacOS").is_dir())
        .ok_or_else(|| {
            UpdateError::Install("The download did not contain an app to install.".to_owned())
        })?;

    let previous = work.join("previous");
    fs::rename(bundle, &previous).map_err(|err| cannot_replace(bundle, &err))?;
    if let Err(err) = fs::rename(&next, bundle) {
        fs::rename(&previous, bundle)?;
        return Err(cannot_replace(bundle, &err));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use tempfile::tempdir;

    #[test]
    fn detects_only_the_copy_the_executable_belongs_to() {
        let image = Path::new("/home/me/Inkling.AppImage");
        let mount = Path::new("/tmp/.mount_InklinAbc");
        let detect = |exe: &str| {
            InstallTarget::detect(
                Some(Package::AppImage),
                Path::new(exe),
                Some(image),
                Some(mount),
            )
        };
        assert_eq!(
            detect("/tmp/.mount_InklinAbc/usr/bin/inkling-desktop"),
            Some(InstallTarget::AppImage(image.to_path_buf()))
        );
        // Started from a terminal that is itself an AppImage: its APPIMAGE is not ours.
        assert_eq!(detect("/opt/inkling/inkling-desktop"), None);

        let mac =
            |exe: &str| InstallTarget::detect(Some(Package::MacApp), Path::new(exe), None, None);
        assert_eq!(
            mac("/Applications/Inkling.app/Contents/MacOS/inkling-desktop"),
            Some(InstallTarget::MacApp("/Applications/Inkling.app".into()))
        );
        assert_eq!(mac("/usr/local/bin/inkling-desktop"), None);
        assert_eq!(
            InstallTarget::detect(None, Path::new("/x/inkling-desktop"), None, None),
            None
        );
    }

    #[cfg(unix)]
    #[test]
    fn replaces_an_appimage_with_an_executable_copy() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempdir().expect("tempdir");
        let current = dir.path().join("Inkling.AppImage");
        let staged = dir.path().join("next.AppImage");
        fs::write(&current, b"old").expect("old");
        fs::write(&staged, b"new").expect("new");

        let after = InstallTarget::AppImage(current.clone())
            .apply(&staged, true)
            .expect("install");

        assert_eq!(after.expect("relaunch").program, current);
        assert_eq!(fs::read(&current).expect("read"), b"new");
        let mode = fs::metadata(&current)
            .expect("metadata")
            .permissions()
            .mode();
        assert_eq!(mode & 0o111, 0o111);
        assert_eq!(fs::read_dir(dir.path()).expect("dir").count(), 2);
    }

    #[cfg(unix)]
    #[test]
    fn swaps_a_mac_bundle_and_keeps_the_old_one_when_the_download_is_bad() {
        let dir = tempdir().expect("tempdir");
        let apps = dir.path().join("Applications");
        let bundle = apps.join("Inkling.app");
        let marker = bundle.join("Contents/MacOS/inkling-desktop");
        fs::create_dir_all(marker.parent().expect("parent")).expect("bundle");
        fs::write(&marker, b"old").expect("old");

        let build = dir.path().join("build/Inkling.app/Contents/MacOS");
        fs::create_dir_all(&build).expect("build");
        fs::write(build.join("inkling-desktop"), b"new").expect("new");
        let archive = dir.path().join("Inkling.app.tar.gz");
        let packed = Command::new("tar")
            .arg("-czf")
            .arg(&archive)
            .arg("-C")
            .arg(dir.path().join("build"))
            .arg("Inkling.app")
            .status()
            .expect("tar");
        assert!(packed.success());
        let broken = dir.path().join("broken.app.tar.gz");
        fs::write(&broken, b"not an archive").expect("broken");

        let target = InstallTarget::MacApp(bundle);
        assert!(target.apply(&broken, true).is_err());
        assert_eq!(fs::read(&marker).expect("read"), b"old");

        target.apply(&archive, true).expect("install");
        assert_eq!(fs::read(&marker).expect("read"), b"new");
        assert_eq!(fs::read_dir(&apps).expect("dir").count(), 1);
    }

    #[test]
    fn an_msi_relaunches_only_when_asked() {
        let staged = Path::new("setup.msi");
        let args = |relaunch| {
            InstallTarget::Msi
                .apply(staged, relaunch)
                .expect("plan")
                .expect("installer")
                .args
        };
        assert_eq!(
            args(true),
            ["/i", "setup.msi", "/passive", "AUTOLAUNCHAPP=True"]
        );
        assert_eq!(args(false), ["/i", "setup.msi", "/passive"]);
    }
}

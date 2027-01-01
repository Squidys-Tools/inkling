//! Cross-platform native Rune desktop packaging for Linux, macOS, and Windows.
//!
//! Replaces `packaging/{linux,macos}/build.sh` and `packaging/windows/build.ps1`.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::version::read_root_version;
use crate::{PackagePlatform, TaskError};

const DESKTOP_BINS: &[&str] = &["inkling-app", "inkling-library", "inkling-command"];
/// Where Windows looks for what is installed for the current user.
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Inkling";

pub(crate) fn build_packages(
    root: &Path,
    platform: PackagePlatform,
    out_dir_override: Option<&Path>,
) -> Result<(), TaskError> {
    let version = read_root_version(root)?;
    let default_sub = match platform {
        PackagePlatform::Linux => "dist/packages/linux",
        PackagePlatform::Macos => "dist/packages/macos",
        PackagePlatform::Windows => "dist/packages/windows",
    };
    let out_dir = out_dir_override.map_or_else(|| root.join(default_sub), Path::to_path_buf);
    fs::create_dir_all(&out_dir)?;

    run_checked(
        Command::new("cargo").current_dir(root).args([
            "build",
            "--release",
            "-p",
            "inkling-app",
            "-p",
            "inkling-service",
            "-p",
            "inkling-cli",
        ]),
        "cargo build --release",
    )?;

    let target_dir =
        std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), PathBuf::from);
    let bin_dir = target_dir.join("release");

    match platform {
        PackagePlatform::Linux => package_linux(root, &bin_dir, &out_dir, &version),
        PackagePlatform::Macos => package_macos(root, &bin_dir, &out_dir, &version),
        PackagePlatform::Windows => package_windows(root, &bin_dir, &out_dir, &version),
    }
}

fn package_linux(
    root: &Path,
    bin_dir: &Path,
    out_dir: &Path,
    version: &str,
) -> Result<(), TaskError> {
    let arch = linux_arch();
    let stage = tempfile::tempdir()?;
    let appdir = stage.path().join("Inkling.AppDir");
    fs::create_dir_all(appdir.join("usr/bin"))?;
    fs::create_dir_all(appdir.join("usr/share/applications"))?;
    fs::create_dir_all(appdir.join("usr/share/icons/hicolor/512x512/apps"))?;

    for bin in DESKTOP_BINS {
        let dst = appdir.join("usr/bin").join(bin);
        fs::copy(bin_dir.join(bin), &dst)?;
        set_executable(&dst)?;
    }

    let icon = root.join("assets/icons/icon.png");
    if icon.is_file() {
        fs::copy(&icon, appdir.join("inkling.png"))?;
        fs::copy(
            &icon,
            appdir.join("usr/share/icons/hicolor/512x512/apps/inkling.png"),
        )?;
    }

    let desktop = render_linux_desktop_entry();
    fs::write(appdir.join("inkling.desktop"), desktop)?;
    fs::write(
        appdir.join("usr/share/applications/inkling.desktop"),
        desktop,
    )?;

    let apprun = appdir.join("AppRun");
    fs::write(&apprun, render_linux_apprun())?;
    set_executable(&apprun)?;

    let appimagetool = resolve_appimagetool(stage.path(), arch)?;
    let appimage_out = out_dir.join(format!("inkling-{version}-linux-{arch}.AppImage"));
    run_checked(
        Command::new(&appimagetool)
            .env("APPIMAGE_EXTRACT_AND_RUN", "1")
            .env("ARCH", arch)
            .arg(&appdir)
            .arg(&appimage_out),
        "appimagetool",
    )?;
    set_executable(&appimage_out)?;
    fs::copy(
        &appimage_out,
        out_dir.join(format!("inkling-linux-{arch}.AppImage")),
    )?;

    let bundle_name = format!("inkling-linux-{arch}");
    let bundle_dir = stage.path().join(&bundle_name);
    fs::create_dir_all(&bundle_dir)?;
    for bin in DESKTOP_BINS {
        let dst = bundle_dir.join(bin);
        fs::copy(bin_dir.join(bin), &dst)?;
        set_executable(&dst)?;
    }

    let versioned = out_dir.join(format!("inkling-{version}-linux-{arch}.tar.gz"));
    let canonical = out_dir.join(format!("inkling-linux-{arch}.tar.gz"));
    run_checked(
        Command::new("tar")
            .arg("-C")
            .arg(stage.path())
            .arg("-czf")
            .arg(&versioned)
            .arg(&bundle_name),
        "tar linux bundle",
    )?;
    fs::copy(&versioned, &canonical)?;
    println!(
        "Linux native Rune packages (.AppImage, CLI tarball) ready in {}",
        out_dir.display()
    );
    Ok(())
}

fn resolve_appimagetool(stage_dir: &Path, arch: &str) -> Result<PathBuf, TaskError> {
    if let Ok(explicit) = std::env::var("APPIMAGETOOL")
        && !explicit.trim().is_empty()
    {
        return Ok(PathBuf::from(explicit));
    }
    if let Some(found) = find_in_path("appimagetool") {
        return Ok(found);
    }
    let dst = stage_dir.join(format!("appimagetool-{arch}.AppImage"));
    let url = format!(
        "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-{arch}.AppImage"
    );
    let client = reqwest::blocking::Client::builder()
        .user_agent("inkling-xtask")
        .build()?;
    let bytes = client.get(&url).send()?.error_for_status()?.bytes()?;
    fs::write(&dst, &bytes)?;
    set_executable(&dst)?;
    Ok(dst)
}

fn package_macos(
    root: &Path,
    bin_dir: &Path,
    out_dir: &Path,
    version: &str,
) -> Result<(), TaskError> {
    let arch = macos_arch();
    let stage = tempfile::tempdir()?;
    let dmg_root = stage.path().join("dmg");
    let app_dir = dmg_root.join("Inkling.app");
    fs::create_dir_all(app_dir.join("Contents/MacOS"))?;
    fs::create_dir_all(app_dir.join("Contents/Resources"))?;

    for bin in DESKTOP_BINS {
        let dst = app_dir.join("Contents/MacOS").join(bin);
        fs::copy(bin_dir.join(bin), &dst)?;
        set_executable(&dst)?;
    }

    let icon = root.join("assets/icons/icon.icns");
    if icon.is_file() {
        fs::copy(&icon, app_dir.join("Contents/Resources/icon.icns"))?;
    }

    fs::write(
        app_dir.join("Contents/Info.plist"),
        render_macos_info_plist(version),
    )?;

    run_checked(
        Command::new("codesign")
            .args(["--force", "--deep", "--sign", "-"])
            .arg(&app_dir),
        "codesign Inkling.app",
    )?;

    let app_tar_versioned = out_dir.join(format!("Inkling-{version}-macos-{arch}.app.tar.gz"));
    let app_tar_canonical = out_dir.join(format!("inkling-macos-{arch}.app.tar.gz"));
    run_checked(
        Command::new("tar")
            .arg("-C")
            .arg(&dmg_root)
            .arg("-czf")
            .arg(&app_tar_versioned)
            .arg("Inkling.app"),
        "tar macOS .app",
    )?;
    fs::copy(&app_tar_versioned, &app_tar_canonical)?;

    #[cfg(unix)]
    std::os::unix::fs::symlink("/Applications", dmg_root.join("Applications"))?;

    let dmg_out = out_dir.join(format!("Inkling-{version}-macos-{arch}.dmg"));
    if dmg_out.exists() {
        fs::remove_file(&dmg_out)?;
    }
    run_checked(
        Command::new("hdiutil")
            .args(["create", "-volname", "Inkling", "-srcfolder"])
            .arg(&dmg_root)
            .args(["-ov", "-format", "UDZO"])
            .arg(&dmg_out),
        "hdiutil create",
    )?;
    fs::copy(&dmg_out, out_dir.join(format!("inkling-macos-{arch}.dmg")))?;

    let bundle_name = format!("inkling-macos-{arch}");
    let bundle_dir = stage.path().join(&bundle_name);
    fs::create_dir_all(&bundle_dir)?;
    for bin in DESKTOP_BINS {
        let dst = bundle_dir.join(bin);
        fs::copy(bin_dir.join(bin), &dst)?;
        set_executable(&dst)?;
    }
    let _ = Command::new("codesign")
        .args(["--force", "--sign", "-"])
        .arg(bundle_dir.join("inkling-app"))
        .status();

    let cli_versioned = out_dir.join(format!("inkling-{version}-macos-{arch}.tar.gz"));
    let cli_canonical = out_dir.join(format!("inkling-macos-{arch}.tar.gz"));
    run_checked(
        Command::new("tar")
            .arg("-C")
            .arg(stage.path())
            .arg("-czf")
            .arg(&cli_versioned)
            .arg(&bundle_name),
        "tar macOS CLI bundle",
    )?;
    fs::copy(&cli_versioned, &cli_canonical)?;
    println!(
        "macOS native Rune packages (.app, .dmg, CLI tarball) ready in {}",
        out_dir.display()
    );
    Ok(())
}

fn package_windows(
    root: &Path,
    bin_dir: &Path,
    out_dir: &Path,
    version: &str,
) -> Result<(), TaskError> {
    let app_exe = bin_dir.join("inkling-app.exe");
    let lib_exe = bin_dir.join("inkling-library.exe");
    let cli_exe = bin_dir.join("inkling-command.exe");
    let icon_path = root.join("assets/icons/icon.ico");

    let versioned_zip = out_dir.join(format!("inkling-{version}-windows-x86_64.zip"));
    let canonical_zip = out_dir.join("inkling-windows-x86_64.zip");
    write_zip(&versioned_zip, &[&app_exe, &lib_exe, &cli_exe])?;
    fs::copy(&versioned_zip, &canonical_zip)?;

    let makensis = find_in_path("makensis")
        .or_else(|| find_in_path("makensis.exe"))
        .or_else(|| {
            let default_path = PathBuf::from(r"C:\Program Files (x86)\NSIS\makensis.exe");
            default_path.is_file().then_some(default_path)
        });

    if let Some(makensis_bin) = makensis {
        let stage = tempfile::tempdir()?;
        let nsi_path = stage
            .path()
            .join(format!("inkling-installer-{version}.nsi"));
        let installer_out = out_dir.join(format!("inkling-setup-{version}-windows-x86_64.exe"));
        let script = render_windows_nsis_script(
            version,
            &installer_out,
            icon_path.is_file().then_some(icon_path.as_path()),
            &app_exe,
            &lib_exe,
            &cli_exe,
        );
        fs::write(&nsi_path, script)?;
        run_checked(Command::new(makensis_bin).arg(&nsi_path), "makensis")?;
        fs::copy(
            &installer_out,
            out_dir.join("inkling-windows-x86_64-setup.exe"),
        )?;
    } else {
        // A release without the installer is one Windows cannot install or update.
        return Err(TaskError::Message(
            "makensis not found; install NSIS to build the Windows installer".to_owned(),
        ));
    }

    println!(
        "Windows native Rune packages (NSIS .exe, portable .zip) ready in {}",
        out_dir.display()
    );
    Ok(())
}

fn write_zip(dst: &Path, files: &[&Path]) -> Result<(), TaskError> {
    let file = File::create(dst)?;
    let mut writer = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for path in files {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| TaskError::Message(format!("invalid filename: {}", path.display())))?;
        writer.start_file(name, options)?;
        let mut src = File::open(path)?;
        io::copy(&mut src, &mut writer)?;
    }
    writer.finish()?;
    Ok(())
}

fn render_linux_desktop_entry() -> &'static str {
    "[Desktop Entry]\n\
Type=Application\n\
Name=Inkling\n\
Comment=Private, local-first visual library and reader\n\
Exec=inkling-app\n\
Icon=inkling\n\
Categories=Utility;Office;\n\
Terminal=false\n\
StartupWMClass=inkling-app\n"
}

fn render_linux_apprun() -> &'static str {
    "#!/usr/bin/env bash\n\
set -euo pipefail\n\
HERE=\"$(dirname \"$(readlink -f \"${0}\")\")\"\n\
export PATH=\"${HERE}/usr/bin:${PATH}\"\n\
exec \"${HERE}/usr/bin/inkling-app\" \"$@\"\n"
}

fn render_macos_info_plist(version: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
<plist version=\"1.0\">\n\
<dict>\n\
  <key>CFBundleDevelopmentRegion</key>\n\
  <string>en</string>\n\
  <key>CFBundleDisplayName</key>\n\
  <string>Inkling</string>\n\
  <key>CFBundleExecutable</key>\n\
  <string>inkling-app</string>\n\
  <key>CFBundleIconFile</key>\n\
  <string>icon.icns</string>\n\
  <key>CFBundleIdentifier</key>\n\
  <string>dev.getinkling.desktop</string>\n\
  <key>CFBundleInfoDictionaryVersion</key>\n\
  <string>6.0</string>\n\
  <key>CFBundleName</key>\n\
  <string>Inkling</string>\n\
  <key>CFBundlePackageType</key>\n\
  <string>APPL</string>\n\
  <key>CFBundleShortVersionString</key>\n\
  <string>{version}</string>\n\
  <key>CFBundleVersion</key>\n\
  <string>{version}</string>\n\
  <key>LSMinimumSystemVersion</key>\n\
  <string>13.4</string>\n\
  <key>NSHighResolutionCapable</key>\n\
  <true/>\n\
</dict>\n\
</plist>\n"
    )
}

fn render_windows_nsis_script(
    version: &str,
    installer_out: &Path,
    icon: Option<&Path>,
    app_exe: &Path,
    lib_exe: &Path,
    cli_exe: &Path,
) -> String {
    let icon_line = icon.map_or_default(|p| format!("Icon \"{}\"\n", p.display()));
    format!(
        "Unicode True\n\
Name \"Inkling {version}\"\n\
OutFile \"{}\"\n\
{icon_line}\
InstallDir \"$LOCALAPPDATA\\Programs\\Inkling\"\n\
RequestExecutionLevel user\n\
\n\
Section \"Install\"\n\
  SetOutPath \"$INSTDIR\"\n\
  File \"{}\"\n\
  File \"{}\"\n\
  File \"{}\"\n\
  CreateDirectory \"$SMPROGRAMS\\Inkling\"\n\
  CreateShortcut \"$SMPROGRAMS\\Inkling\\Inkling.lnk\" \"$INSTDIR\\inkling-app.exe\"\n\
  WriteUninstaller \"$INSTDIR\\Uninstall.exe\"\n\
  WriteRegStr HKCU \"{UNINSTALL_KEY}\" \"DisplayName\" \"Inkling\"\n\
  WriteRegStr HKCU \"{UNINSTALL_KEY}\" \"DisplayVersion\" \"{version}\"\n\
  WriteRegStr HKCU \"{UNINSTALL_KEY}\" \"DisplayIcon\" \"$INSTDIR\\inkling-app.exe\"\n\
  WriteRegStr HKCU \"{UNINSTALL_KEY}\" \"Publisher\" \"getinkling\"\n\
  WriteRegStr HKCU \"{UNINSTALL_KEY}\" \"InstallLocation\" \"$INSTDIR\"\n\
  WriteRegStr HKCU \"{UNINSTALL_KEY}\" \"UninstallString\" '$\\\"$INSTDIR\\Uninstall.exe$\\\"'\n\
  WriteRegDWORD HKCU \"{UNINSTALL_KEY}\" \"NoModify\" 1\n\
  WriteRegDWORD HKCU \"{UNINSTALL_KEY}\" \"NoRepair\" 1\n\
SectionEnd\n\
\n\
Section \"Uninstall\"\n\
  DeleteRegKey HKCU \"{UNINSTALL_KEY}\"\n\
  Delete \"$SMPROGRAMS\\Inkling\\Inkling.lnk\"\n\
  RMDir \"$SMPROGRAMS\\Inkling\"\n\
  Delete \"$INSTDIR\\inkling-app.exe\"\n\
  Delete \"$INSTDIR\\inkling-library.exe\"\n\
  Delete \"$INSTDIR\\inkling-command.exe\"\n\
  Delete \"$INSTDIR\\Uninstall.exe\"\n\
  RMDir \"$INSTDIR\"\n\
SectionEnd\n",
        installer_out.display(),
        app_exe.display(),
        lib_exe.display(),
        cli_exe.display(),
    )
}

const fn linux_arch() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "aarch64"
    } else {
        "x86_64"
    }
}

const fn macos_arch() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "aarch64"
    } else {
        "x86_64"
    }
}

fn find_in_path(name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

#[cfg(unix)]
fn set_executable(path: &Path) -> Result<(), TaskError> {
    use std::os::unix::fs::PermissionsExt as _;
    let mut perms = fs::metadata(path)?.permissions();
    perms.set_mode(0o755);
    fs::set_permissions(path, perms)?;
    Ok(())
}

#[cfg(not(unix))]
fn set_executable(_path: &Path) -> Result<(), TaskError> {
    Ok(())
}

fn run_checked(cmd: &mut Command, label: &str) -> Result<(), TaskError> {
    let status = cmd.status()?;
    if !status.success() {
        return Err(TaskError::Message(format!(
            "{label} failed with exit status {status}"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_package_metadata_cleanly() {
        let plist = render_macos_info_plist("0.2.1");
        assert!(plist.contains("<string>0.2.1</string>"));
        assert!(plist.contains("<string>inkling-app</string>"));

        let desktop = render_linux_desktop_entry();
        assert!(desktop.contains("Exec=inkling-app"));
        assert!(desktop.contains("Icon=inkling"));

        let nsi = render_windows_nsis_script(
            "0.2.1",
            Path::new("out.exe"),
            Some(Path::new("icon.ico")),
            Path::new("inkling-app.exe"),
            Path::new("inkling-library.exe"),
            Path::new("inkling-command.exe"),
        );
        assert!(nsi.contains("Name \"Inkling 0.2.1\""));
        assert!(nsi.contains("Icon \"icon.ico\""));
        assert!(nsi.contains(&format!(
            "WriteRegStr HKCU \"{UNINSTALL_KEY}\" \"DisplayVersion\" \"0.2.1\""
        )));
        assert!(nsi.contains(&format!("DeleteRegKey HKCU \"{UNINSTALL_KEY}\"")));
    }
}

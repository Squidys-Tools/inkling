use std::path::Path;

/// How a desktop build was packaged, which is the only file that can replace it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Package {
    AppImage,
    MacApp,
    Nsis,
    Msi,
}

impl Package {
    fn matches(self, filename: &str) -> bool {
        let lower = filename.to_ascii_lowercase();
        let has_ext = |ext: &str| {
            Path::new(filename)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case(ext))
        };
        match self {
            Self::AppImage => has_ext("appimage"),
            // The CLI archive for macOS is a `.tar.gz` too.
            Self::MacApp => has_ext("gz") && lower.ends_with(".app.tar.gz"),
            // `contains("setup")` keeps out any other executable a release carries.
            Self::Nsis => has_ext("exe") && lower.contains("setup"),
            Self::Msi => has_ext("msi"),
        }
    }
}

/// Platform matcher used to pick the correct unsigned installer/archive asset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TargetPlatform {
    pub os: &'static str,
    pub arch: &'static str,
    /// Narrows the match to the file that replaces this install.
    pub package: Option<Package>,
}

impl TargetPlatform {
    #[must_use]
    pub const fn current() -> Self {
        Self {
            os: std::env::consts::OS,
            arch: std::env::consts::ARCH,
            package: None,
        }
    }

    /// Returns true if a release asset filename matches this target platform.
    #[must_use]
    pub fn matches_asset(self, filename: &str) -> bool {
        let path = Path::new(filename);
        let lower = filename.to_ascii_lowercase();
        let has_ext = |ext: &str| {
            path.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case(ext))
        };
        let os_ok = match self.os {
            "macos" => has_ext("dmg") || (lower.contains("macos") && lower.ends_with(".tar.gz")),
            "windows" => {
                has_ext("exe") || has_ext("msi") || (lower.contains("windows") && has_ext("zip"))
            }
            "linux" => {
                has_ext("appimage")
                    || has_ext("deb")
                    || (lower.contains("linux") && lower.ends_with(".tar.gz"))
            }
            _ => false,
        };
        if !self
            .package
            .map_or(os_ok, |package| package.matches(filename))
        {
            return false;
        }
        let arch_tokens: &[&str] = match self.arch {
            "aarch64" => &["arm64", "aarch64"],
            "x86_64" => &["x64", "x86_64", "amd64"],
            _ => &[],
        };
        let mentions_any_arch = ["arm64", "aarch64", "x64", "x86_64", "amd64"]
            .iter()
            .any(|tok| lower.contains(tok));
        !mentions_any_arch || arch_tokens.iter().any(|tok| lower.contains(tok))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_macos_dmg_and_canonical_tar_gz_archives() {
        let mac_arm = TargetPlatform {
            os: "macos",
            arch: "aarch64",
            package: None,
        };
        assert!(mac_arm.matches_asset("Inkling-0.2.0-arm64.dmg"));
        assert!(mac_arm.matches_asset("inkling-0.2.0-macos-aarch64.tar.gz"));
        assert!(mac_arm.matches_asset("inkling-0.2.0-macos-arm64.tar.gz"));
        assert!(!mac_arm.matches_asset("inkling-0.2.0-macos-x86_64.tar.gz"));
        assert!(!mac_arm.matches_asset("inkling-0.2.0-linux-aarch64.tar.gz"));
        assert!(!mac_arm.matches_asset("inkling-0.2.0-windows-aarch64.zip"));
    }

    #[test]
    fn matches_linux_appimage_deb_and_canonical_tar_gz_archives() {
        let linux_x64 = TargetPlatform {
            os: "linux",
            arch: "x86_64",
            package: None,
        };
        assert!(linux_x64.matches_asset("Inkling-0.2.0-x64.AppImage"));
        assert!(linux_x64.matches_asset("inkling_0.2.0_amd64.deb"));
        assert!(linux_x64.matches_asset("inkling-0.2.0-linux-x86_64.tar.gz"));
        assert!(!linux_x64.matches_asset("inkling-0.2.0-linux-arm64.tar.gz"));
        assert!(!linux_x64.matches_asset("inkling-0.2.0-macos-x86_64.tar.gz"));
    }

    #[test]
    fn matches_windows_exe_msi_and_canonical_zip_archives() {
        let win_x64 = TargetPlatform {
            os: "windows",
            arch: "x86_64",
            package: None,
        };
        assert!(win_x64.matches_asset("Inkling-0.2.0-x64-setup.exe"));
        assert!(win_x64.matches_asset("Inkling-0.2.0-x64.msi"));
        assert!(win_x64.matches_asset("inkling-0.2.0-windows-x86_64.zip"));
        assert!(!win_x64.matches_asset("inkling-0.2.0-windows-arm64.zip"));
        assert!(!win_x64.matches_asset("inkling-0.2.0-linux-x86_64.tar.gz"));
    }

    #[test]
    fn an_installed_copy_takes_only_the_file_that_can_replace_it() {
        // The names one release publishes, in the order the updater considers them.
        let assets = [
            "Inkling-0.2.1-macos-aarch64.app.tar.gz",
            "Inkling-0.2.1-macos-aarch64.dmg",
            "inkling-0.2.1-linux-x86_64.AppImage",
            "inkling-0.2.1-linux-x86_64.tar.gz",
            "inkling-0.2.1-macos-aarch64.tar.gz",
            "inkling-0.2.1-windows-x86_64.msi",
            "inkling-0.2.1-windows-x86_64.zip",
            "inkling-setup-0.2.1-windows-x86_64.exe",
        ];
        for (os, arch, package, expected) in [
            ("linux", "x86_64", Package::AppImage, assets[2]),
            ("macos", "aarch64", Package::MacApp, assets[0]),
            ("windows", "x86_64", Package::Msi, assets[5]),
            ("windows", "x86_64", Package::Nsis, assets[7]),
        ] {
            let platform = TargetPlatform {
                os,
                arch,
                package: Some(package),
            };
            let matched: Vec<_> = assets
                .iter()
                .filter(|name| platform.matches_asset(name))
                .collect();
            assert_eq!(matched, [&expected], "{package:?}");
        }
    }
}

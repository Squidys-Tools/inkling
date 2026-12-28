use std::path::Path;

/// Platform matcher used to pick the correct unsigned installer/archive asset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TargetPlatform {
    pub os: &'static str,
    pub arch: &'static str,
}

impl TargetPlatform {
    #[must_use]
    pub const fn current() -> Self {
        Self {
            os: std::env::consts::OS,
            arch: std::env::consts::ARCH,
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
        if !os_ok {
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
        };
        assert!(win_x64.matches_asset("Inkling-0.2.0-x64-setup.exe"));
        assert!(win_x64.matches_asset("Inkling-0.2.0-x64.msi"));
        assert!(win_x64.matches_asset("inkling-0.2.0-windows-x86_64.zip"));
        assert!(!win_x64.matches_asset("inkling-0.2.0-windows-arm64.zip"));
        assert!(!win_x64.matches_asset("inkling-0.2.0-linux-x86_64.tar.gz"));
    }
}

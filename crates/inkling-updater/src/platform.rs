/// How a desktop build was packaged, which is the only file that can replace it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Package {
    AppImage,
    MacApp,
    Nsis,
    Msi,
}

impl Package {
    fn matches(self, bytes: &[u8]) -> bool {
        match self {
            Self::AppImage => has_ext_ci(bytes, b".appimage"),
            // The CLI archive for macOS is a `.tar.gz` too.
            Self::MacApp => ends_with_ascii_ci(bytes, b".app.tar.gz"),
            // `contains("setup")` keeps out any other executable a release carries.
            Self::Nsis => has_ext_ci(bytes, b".exe") && contains_ascii_ci(bytes, b"setup"),
            Self::Msi => has_ext_ci(bytes, b".msi"),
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

#[inline]
#[must_use]
fn ends_with_ascii_ci(bytes: &[u8], suffix: &[u8]) -> bool {
    bytes
        .len()
        .checked_sub(suffix.len())
        .is_some_and(|start| bytes[start..].eq_ignore_ascii_case(suffix))
}

#[inline]
#[must_use]
fn contains_ascii_ci(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() {
        return true;
    }
    let first = needle[0];
    let Some(limit) = haystack.len().checked_sub(needle.len()) else {
        return false;
    };
    let mut i = 0_usize;
    while i <= limit {
        if haystack[i].eq_ignore_ascii_case(&first)
            && haystack[i..i + needle.len()].eq_ignore_ascii_case(needle)
        {
            return true;
        }
        i += 1;
    }
    false
}

#[inline]
#[must_use]
fn has_ext_ci(bytes: &[u8], dot_ext: &[u8]) -> bool {
    // `Path::extension` returns `None` for dotfiles like `.dmg` (dot at index 0 or right after separator).
    let Some(dot_idx) = bytes.len().checked_sub(dot_ext.len()) else {
        return false;
    };
    dot_idx > 0
        && bytes[dot_idx - 1] != b'/'
        && bytes[dot_idx - 1] != b'\\'
        && bytes[dot_idx..].eq_ignore_ascii_case(dot_ext)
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
        let bytes = filename.as_bytes();
        let kind_ok = self.package.map_or_else(
            || match self.os {
                "macos" => {
                    has_ext_ci(bytes, b".dmg")
                        || (ends_with_ascii_ci(bytes, b".tar.gz")
                            && contains_ascii_ci(bytes, b"macos"))
                }
                "windows" => {
                    has_ext_ci(bytes, b".exe")
                        || has_ext_ci(bytes, b".msi")
                        || (has_ext_ci(bytes, b".zip") && contains_ascii_ci(bytes, b"windows"))
                }
                "linux" => {
                    has_ext_ci(bytes, b".appimage")
                        || has_ext_ci(bytes, b".deb")
                        || (ends_with_ascii_ci(bytes, b".tar.gz")
                            && contains_ascii_ci(bytes, b"linux"))
                }
                _ => false,
            },
            |package| package.matches(bytes),
        );
        if !kind_ok {
            return false;
        }
        let has_arm64 = contains_ascii_ci(bytes, b"arm64") || contains_ascii_ci(bytes, b"aarch64");
        let has_x64 = contains_ascii_ci(bytes, b"x64")
            || contains_ascii_ci(bytes, b"x86_64")
            || contains_ascii_ci(bytes, b"amd64");
        if !has_arm64 && !has_x64 {
            return true;
        }
        match self.arch {
            "aarch64" => has_arm64,
            "x86_64" => has_x64,
            _ => false,
        }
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

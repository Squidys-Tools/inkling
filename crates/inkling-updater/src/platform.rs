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

    /// Returns true if a GitHub release asset filename matches this target platform.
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
            "windows" => has_ext("exe") || has_ext("msi"),
            "linux" => has_ext("appimage") || has_ext("deb"),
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

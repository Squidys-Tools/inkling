//! Platform-specific window chrome, drag bands, and keyboard accelerator formatting.

use rune::Chrome;

/// Operating system family for native chrome and shortcut conventions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlatformKind {
    MacOs,
    Windows,
    Linux,
}

/// Detects the current target platform at compile time.
#[must_use]
pub const fn current_platform() -> PlatformKind {
    #[cfg(target_os = "macos")]
    {
        PlatformKind::MacOs
    }
    #[cfg(target_os = "windows")]
    {
        PlatformKind::Windows
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        PlatformKind::Linux
    }
}

/// Returns native `rune::Chrome` tailored to macOS, Windows, and Linux.
///
/// - macOS: full-size content view with centered traffic lights inside the sidebar header and
///   native window drag bands.
/// - Windows / Linux: full-size content with native drag bands and clean platform frame.
#[must_use]
pub const fn window_chrome(platform: PlatformKind) -> Chrome {
    match platform {
        PlatformKind::MacOs => Chrome {
            full_size_content: true,
            traffic_lights: Some((16.0, 24.0)),
            drag_regions: true,
        },
        PlatformKind::Windows | PlatformKind::Linux => Chrome {
            full_size_content: true,
            traffic_lights: None,
            drag_regions: true,
        },
    }
}

/// Formats a canonical shortcut (`"cmd+k"`, `"cmd+shift+b"`) using platform-native glyphs
/// (`⌘K` / `⇧⌘B` on macOS, `Ctrl+K` / `Ctrl+Shift+B` on Windows & Linux).
#[must_use]
pub fn format_shortcut(platform: PlatformKind, canonical: &str) -> String {
    let parts: Vec<&str> = canonical.split('+').collect();
    match platform {
        PlatformKind::MacOs => {
            let mut ctrl = false;
            let mut alt = false;
            let mut shift = false;
            let mut cmd = false;
            let mut key = String::new();
            for part in parts {
                match part.to_ascii_lowercase().as_str() {
                    "ctrl" => ctrl = true,
                    "alt" | "opt" => alt = true,
                    "shift" => shift = true,
                    "cmd" | "primary" => cmd = true,
                    "comma" | "," => key.push(','),
                    "slash" | "/" => key.push('/'),
                    "esc" => key.push_str("Esc"),
                    "left" => key.push('←'),
                    "right" => key.push('→'),
                    "delete" => key.push('⌫'),
                    other => key.push_str(&other.to_ascii_uppercase()),
                }
            }
            let mut out = String::new();
            if ctrl {
                out.push('⌃');
            }
            if alt {
                out.push('⌥');
            }
            if shift {
                out.push('⇧');
            }
            if cmd {
                out.push('⌘');
            }
            out.push_str(&key);
            out
        }
        PlatformKind::Windows | PlatformKind::Linux => {
            let formatted: Vec<String> = parts
                .into_iter()
                .map(|part| match part.to_ascii_lowercase().as_str() {
                    "cmd" | "primary" | "ctrl" => "Ctrl".to_owned(),
                    "shift" => "Shift".to_owned(),
                    "alt" | "opt" => "Alt".to_owned(),
                    "comma" | "," => ",".to_owned(),
                    "slash" | "/" => "/".to_owned(),
                    "esc" => "Esc".to_owned(),
                    "left" => "Left".to_owned(),
                    "right" => "Right".to_owned(),
                    "delete" => "Delete".to_owned(),
                    other => other.to_ascii_uppercase(),
                })
                .collect();
            formatted.join("+")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_shortcuts_idiomatically_per_platform() {
        assert_eq!(format_shortcut(PlatformKind::MacOs, "cmd+k"), "⌘K");
        assert_eq!(format_shortcut(PlatformKind::MacOs, "cmd+shift+b"), "⇧⌘B");
        assert_eq!(format_shortcut(PlatformKind::Windows, "cmd+k"), "Ctrl+K");
        assert_eq!(
            format_shortcut(PlatformKind::Linux, "cmd+shift+b"),
            "Ctrl+Shift+B"
        );
    }

    #[test]
    fn macos_enables_traffic_lights_and_windows_linux_omit_them() {
        assert!(window_chrome(PlatformKind::MacOs).traffic_lights.is_some());
        assert!(
            window_chrome(PlatformKind::Windows)
                .traffic_lights
                .is_none()
        );
        assert!(window_chrome(PlatformKind::Linux).traffic_lights.is_none());
    }
}

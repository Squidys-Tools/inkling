//! Homebrew cask and formula rendering for `getinkling/homebrew-tap`.

use std::fs;
use std::path::{Path, PathBuf};

use super::github::ReleaseManifest;
use crate::TaskError;

struct CaskSpec<'a> {
    cask_name: &'a str,
    app_name: &'a str,
    desc: &'a str,
    version: &'a str,
    sha256: &'a str,
    tag: &'a str,
    dmg_name: &'a str,
    conflicts_stable: bool,
}

fn render_cask(spec: &CaskSpec<'_>) -> String {
    let conflict = if spec.conflicts_stable {
        "  conflicts_with cask: \"inkling\"\n"
    } else {
        ""
    };
    format!(
        concat!(
            "cask \"{cask_name}\" do\n",
            "  version \"{version}\"\n",
            "  sha256 \"{sha256}\"\n",
            "\n",
            "  url \"https://dl.getinkling.dev/{tag}/{dmg_name}\"\n",
            "  name \"{app_name}\"\n",
            "  desc \"{desc}\"\n",
            "  homepage \"https://getinkling.dev\"\n",
            "\n",
            "{conflict}",
            "  depends_on arch: :arm64\n",
            "  depends_on macos: :monterey\n",
            "\n",
            "  app \"Inkling.app\"\n",
            "\n",
            "  zap trash: [\n",
            "    \"~/Library/Application Support/dev.getinkling.desktop\",\n",
            "    \"~/Library/Caches/dev.getinkling.desktop\",\n",
            "    \"~/Library/Preferences/dev.getinkling.desktop.plist\",\n",
            "    \"~/Library/Saved Application State/dev.getinkling.desktop.savedState\",\n",
            "  ]\n",
            "end\n",
        ),
        cask_name = spec.cask_name,
        version = spec.version,
        sha256 = spec.sha256,
        tag = spec.tag,
        dmg_name = spec.dmg_name,
        app_name = spec.app_name,
        desc = spec.desc,
        conflict = conflict,
    )
}

fn render_formula(
    version: &str,
    tag: &str,
    mac_tar: &str,
    mac_sha: &str,
    linux_tar: &str,
    linux_sha: &str,
) -> String {
    format!(
        concat!(
            "class InklingCli < Formula\n",
            "  desc \"CLI and local library daemon for Inkling\"\n",
            "  homepage \"https://getinkling.dev\"\n",
            "  version \"{version}\"\n",
            "  license \"MIT\"\n",
            "\n",
            "  on_macos do\n",
            "    on_arm do\n",
            "      url \"https://dl.getinkling.dev/{tag}/{mac_tar}\"\n",
            "      sha256 \"{mac_sha}\"\n",
            "    end\n",
            "  end\n",
            "\n",
            "  on_linux do\n",
            "    on_intel do\n",
            "      url \"https://dl.getinkling.dev/{tag}/{linux_tar}\"\n",
            "      sha256 \"{linux_sha}\"\n",
            "    end\n",
            "  end\n",
            "\n",
            "  def install\n",
            "    bin.install \"inkling-command\"\n",
            "    bin.install \"inkling-library\"\n",
            "  end\n",
            "\n",
            "  test do\n",
            "    assert_match version.to_s, shell_output(\"#{{bin}}/inkling-command --version\")\n",
            "  end\n",
            "end\n",
        ),
        version = version,
        tag = tag,
        mac_tar = mac_tar,
        mac_sha = mac_sha,
        linux_tar = linux_tar,
        linux_sha = linux_sha,
    )
}

pub(crate) fn update_homebrew_tap(
    manifest_path: &Path,
    tap_dir: &Path,
    base_version: &str,
    update_stable: bool,
    update_nightly: bool,
) -> Result<Vec<PathBuf>, TaskError> {
    let manifest: ReleaseManifest = serde_json::from_str(&fs::read_to_string(manifest_path)?)?;
    let dmg_name = format!("Inkling-{base_version}-macos-aarch64.dmg");
    let mac_tar = format!("inkling-{base_version}-macos-aarch64.tar.gz");
    let linux_tar = format!("inkling-{base_version}-linux-x86_64.tar.gz");

    let dmg_sha = manifest.assets.get(&dmg_name).map(|a| a.sha256.as_str());
    let mac_sha = manifest.assets.get(&mac_tar).map(|a| a.sha256.as_str());
    let linux_sha = manifest.assets.get(&linux_tar).map(|a| a.sha256.as_str());

    let mut written = Vec::new();
    if update_nightly && let Some(sha) = dmg_sha {
        let path = tap_dir.join("Casks/inkling-nightly.rb");
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(
            &path,
            render_cask(&CaskSpec {
                cask_name: "inkling-nightly",
                app_name: "Inkling Nightly",
                desc: "Beta / nightly build of Inkling — private, local-first visual library and reader",
                version: &manifest.version,
                sha256: sha,
                tag: &manifest.tag,
                dmg_name: &dmg_name,
                conflicts_stable: true,
            }),
        )?;
        written.push(path);
    }

    if update_stable {
        if let Some(sha) = dmg_sha {
            let path = tap_dir.join("Casks/inkling.rb");
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(
                &path,
                render_cask(&CaskSpec {
                    cask_name: "inkling",
                    app_name: "Inkling",
                    desc: "Private, local-first visual library and reader",
                    version: &manifest.version,
                    sha256: sha,
                    tag: &manifest.tag,
                    dmg_name: &dmg_name,
                    conflicts_stable: false,
                }),
            )?;
            written.push(path);
        }
        if let (Some(m_sha), Some(l_sha)) = (mac_sha, linux_sha) {
            let path = tap_dir.join("Formula/inkling-cli.rb");
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(
                &path,
                render_formula(
                    &manifest.version,
                    &manifest.tag,
                    &mac_tar,
                    m_sha,
                    &linux_tar,
                    l_sha,
                ),
            )?;
            written.push(path);
        }
    }

    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::release::ReleaseChannel;
    use crate::release::github::generate_metadata_files;

    #[test]
    fn renders_casks_and_formula_from_manifest() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let assets_dir = tmp.path().join("assets");
        let tap_dir = tmp.path().join("tap");
        fs::create_dir_all(&assets_dir).expect("mkdir");
        fs::write(assets_dir.join("Inkling-0.4.0-macos-aarch64.dmg"), b"dmg").expect("dmg");
        fs::write(
            assets_dir.join("inkling-0.4.0-macos-aarch64.tar.gz"),
            b"mac",
        )
        .expect("mac");
        fs::write(assets_dir.join("inkling-0.4.0-linux-x86_64.tar.gz"), b"lin").expect("lin");

        generate_metadata_files(
            &assets_dir,
            "getinkling/inkling",
            "0.4.0",
            "v0.4.0",
            ReleaseChannel::Stable,
            Some("2027-01-02T05:00:00Z"),
        )
        .expect("metadata");

        let written = update_homebrew_tap(
            &assets_dir.join("manifest.json"),
            &tap_dir,
            "0.4.0",
            true,
            true,
        )
        .expect("homebrew");
        assert_eq!(written.len(), 3);
        let nightly =
            fs::read_to_string(tap_dir.join("Casks/inkling-nightly.rb")).expect("nightly");
        assert!(nightly.starts_with("cask \"inkling-nightly\" do\n  version \"0.4.0\"\n"));
        let stable = fs::read_to_string(tap_dir.join("Casks/inkling.rb")).expect("stable");
        assert!(
            stable.contains(
                "url \"https://dl.getinkling.dev/v0.4.0/Inkling-0.4.0-macos-aarch64.dmg\""
            )
        );
        let formula = fs::read_to_string(tap_dir.join("Formula/inkling-cli.rb")).expect("formula");
        assert!(formula.contains("class InklingCli < Formula"));
    }
}

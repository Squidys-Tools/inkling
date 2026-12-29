# Sourced by the Linux and macOS build scripts. Installs Rune's `rune` CLI at the
# same revision the app is built against, so the bundler never drifts from it.
install_rune_cli() {
  local rev
  rev="$(sed -nE 's/^rune = \{ git = "[^"]+", rev = "([0-9a-f]{40})".*/\1/p' "$ROOT_DIR/Cargo.toml")"
  if [[ -z "$rev" ]]; then
    echo "Could not read the Rune revision from Cargo.toml" >&2
    return 1
  fi
  cargo install --locked --git https://github.com/anomalyco/rune --rev "$rev" rune-cli
  RUNE="${CARGO_HOME:-$HOME/.cargo}/bin/rune"
}

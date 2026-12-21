#!/usr/bin/env bash
# Lodestone dev-environment setup for Ubuntu 26.04 (uses the apt Rust toolchain).
# Run it yourself: bash scripts/setup-dev.sh
set -euo pipefail

echo "==> 1/4 System packages (needs sudo): Tauri 2 build deps + clippy + rustfmt"
sudo apt install -y \
  build-essential curl wget file pkg-config \
  libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev \
  libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev \
  rust-clippy rustfmt \
  rpm   # only needed to build the .rpm installer in phase 13

echo "==> 2/4 pnpm (via npm, no sudo; uses your nvm Node)"
npm install -g pnpm@latest
pnpm --version

echo "==> 3/4 Verify toolchain"
cargo --version
cargo clippy --version
cargo fmt --version
pkg-config --modversion webkit2gtk-4.1

echo "==> 4/4 Check crates.io reachability"
if curl -s -m 20 -o /dev/null https://index.crates.io/config.json; then
  echo "crates.io OK"
else
  echo "!! crates.io is NOT reachable. Cargo cannot download crates."
  echo "   Fix one of these ways, then re-run this check:"
  echo "   a) Set a proxy:  export HTTPS_PROXY=http://host:port  (add it to ~/.bashrc)"
  echo "   b) Use a crates.io mirror in ~/.cargo/config.toml, e.g.:"
  echo '        [source.crates-io]'
  echo '        replace-with = "mirror"'
  echo '        [source.mirror]'
  echo '        registry = "sparse+https://<your-mirror>/index/"'
  exit 1
fi
echo "All good."

#!/usr/bin/env bash
# Lodestone dev-environment setup for Ubuntu 26.04 (uses the apt Rust toolchain).
# Read it first, then run: bash scripts/setup-dev.sh
set -euo pipefail

RUST_VER=1.97
RUST_BIN="/usr/lib/rust-${RUST_VER}/bin"
# The version of package.json, with the sum of its package. Another file is refused.
PNPM="pnpm@12.30.1+sha512.d097715d3b7b03933428fe0674dbcebd8feba73d08a05d9e0280138846b4aefecf56d8bf809fca0cd7e7362f28e16cb5fdd5fcd9effd5b44269da9895d4ac7a9"

echo "==> 1/5 System packages (needs sudo): Tauri 2 build deps + Rust ${RUST_VER} (rustc, cargo, clippy, rustfmt)"
sudo apt install -y \
  build-essential curl wget file pkg-config \
  libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev \
  libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev \
  "rustc-${RUST_VER}" "cargo-${RUST_VER}" "rust-${RUST_VER}-clippy" "rustfmt-${RUST_VER}" \
  rpm   # only needed to build the .rpm installer

echo "==> 2/5 Put Rust ${RUST_VER} first on PATH (appends one line to ~/.bashrc and ~/.profile)"
PATH_LINE="export PATH=\"${RUST_BIN}:\$PATH\"  # Rust ${RUST_VER} for Lodestone"
for rc in "$HOME/.bashrc" "$HOME/.profile"; do
  if [ -f "$rc" ] && grep -qF "$RUST_BIN" "$rc"; then
    echo "already in $rc"
  else
    echo "$PATH_LINE" >> "$rc"
    echo "added to $rc"
  fi
done
export PATH="${RUST_BIN}:$PATH"

echo "==> 3/5 pnpm (via the corepack of your Node, no sudo with nvm)"
if command -v pnpm >/dev/null 2>&1; then
  echo "pnpm already installed: $(pnpm --version)"
elif command -v corepack >/dev/null 2>&1; then
  corepack enable pnpm
  corepack prepare "$PNPM" --activate
  pnpm --version
else
  echo "!! This Node has no corepack. Install pnpm as https://pnpm.io/installation says, then run this again."
  exit 1
fi

echo "==> 4/5 Verify toolchain"
cargo --version
rustc --version
cargo clippy --version
cargo fmt --version
pkg-config --modversion webkit2gtk-4.1

echo "==> 5/5 Check crates.io reachability"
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
echo "All good. Open a new terminal (or run: source ~/.bashrc) so Rust ${RUST_VER} is used."

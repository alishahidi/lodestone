#!/usr/bin/env bash
# Builds the packages for Linux into target/packages, with SHA256SUMS: bash scripts/package.sh
# The release uses it too. Run it on the oldest system that should work: the packages need its C library or a newer one.
set -euo pipefail
cd "$(dirname "$0")/.."

helpers=(lodestone lodestone-hook lodestone-mcp-server)
triple=$(rustc -vV | sed -n 's/^host: //p')
version=$(cargo metadata --no-deps --format-version=1 --locked | node -pe 'JSON.parse(require("fs").readFileSync(0, "utf8")).packages.find((p) => p.name === "lodestone-app").version')
out=target/packages
made=target/release/bundle
rm -rf "$out" "$made"
mkdir -p "$out" app/src-tauri/binaries

echo "Lodestone $version for $triple"
cargo build --release --locked "${helpers[@]/#/--package=}"
# Tauri takes the helpers under this name, and puts them beside the app under their own.
for name in "${helpers[@]}"; do cp "target/release/$name" "app/src-tauri/binaries/$name-$triple"; done
node scripts/third-party.mjs
pnpm tauri build --config app/src-tauri/tauri.package.conf.json -- --locked

cp "$made"/appimage/*.AppImage "$made"/rpm/*.rpm "$out/"

# For Debian "0.1.0-alpha.1" is newer than "0.1.0", so the final version would never replace it. "0.1.0~alpha.1" is older.
deb=$(ls "$made"/deb/*.deb)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
dpkg-deb -R "$deb" "$work/deb"
sed -i "s/^Version: .*/Version: ${version/-/\~}/" "$work/deb/DEBIAN/control"
dpkg-deb --root-owner-group -Zxz -b "$work/deb" "$out/$(basename "$deb")" > /dev/null

(cd "$out" && sha256sum -- * > SHA256SUMS && ls -l && cat SHA256SUMS)

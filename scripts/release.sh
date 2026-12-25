#!/usr/bin/env bash
# Makes a release with one command: bash scripts/release.sh 0.1.0-alpha.3
# It asks before it pushes. The tag starts release.yml, which tries the packages and publishes them.
set -euo pipefail
cd "$(dirname "$0")/.."
stop() { echo "Error: $*" >&2; exit 1; }

version=${1:-}
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+(-(alpha|beta|rc)\.[0-9]+)?$ ]] || stop "Give a version, such as 0.1.0-alpha.3."
tag=v$version
[ -z "$(git status --porcelain)" ] || stop "There are changes that are not committed."
git fetch --quiet --tags origin main
[ "$(git rev-parse HEAD)" = "$(git rev-parse origin/main)" ] || stop "This is not the newest commit of main on GitHub."
[ -z "$(git tag --list "$tag")" ] || stop "$tag is there already."
bash scripts/release-notes.sh Unreleased > /dev/null || stop "Write under \"## [Unreleased]\" what changed for users."

undo() { git checkout --quiet -- Cargo.toml Cargo.lock CHANGELOG.md; }
trap undo EXIT
sed -i "0,/^version = \".*\"$/s//version = \"$version\"/" Cargo.toml
sed -i "s/^## \[Unreleased\]$/## [$version] - $(date +%F)/" CHANGELOG.md
link="[$version]: https://github.com/alishahidi/lodestone/releases/tag/$tag"
awk -v link="$link" '!done && /^\[[0-9][^]]*\]: / { print link; done = 1 } { print }' CHANGELOG.md > CHANGELOG.md.new
mv CHANGELOG.md.new CHANGELOG.md
cargo update --workspace --quiet

git --no-pager diff
read -r -p "Release $version to everybody? Write yes: " answer
[ "$answer" = yes ] || stop "Nothing was released, and the files are as before."
trap - EXIT
git commit --quiet -m "chore(release): prepare $version" -- Cargo.toml Cargo.lock CHANGELOG.md
git push origin HEAD:main

echo "Waiting for CI."
commit=$(git rev-parse HEAD) run=
for _ in $(seq 30); do
  run=$(gh run list --workflow ci.yml --commit "$commit" --json databaseId --jq '.[0].databaseId // empty')
  [ -z "$run" ] || break
  sleep 4
done
[ -n "$run" ] || stop "CI did not start. There is no tag yet."
gh run watch "$run" --exit-status --interval 30 > /dev/null || stop "CI is red, so there is no tag. Correct it on main, then: git tag -a $tag -m \"Lodestone $version\" && git push origin $tag"

git tag -a "$tag" -m "Lodestone $version"
git push origin "$tag"
echo "GitHub tries and publishes it now: https://github.com/alishahidi/lodestone/actions/workflows/release.yml"

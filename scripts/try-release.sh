#!/usr/bin/env bash
# Tries the packages of a new version on one system, in a container, as a user would get them:
#
#   bash scripts/try-release.sh debian:12 FOLDER v0.1.0-alpha.3 v0.1.0-alpha.2
#
# FOLDER has one folder for each of the two versions, with the files of its release. install.sh installs the old version
# from a pretend GitHub, updates it, starts the app and removes it. Any step that goes wrong ends this with an error.
set -euo pipefail
image=$1 files=$(realpath "$2") new=$3 old=$4
here=$(cd "$(dirname "$0")/.." && pwd)
for tag in "$old" "$new"; do (cd "$files/$tag" && sha256sum --quiet --check SHA256SUMS); done

ready=$(mktemp)
python3 "$here/scripts/try-release/server.py" "$files" "$new" "$old" > "$ready" &
server=$!
trap 'kill "$server" 2>/dev/null || true; rm -f "$ready"' EXIT
for _ in $(seq 50); do [ -s "$ready" ] && break; sleep 0.1; done
read -r old_port new_port < "$ready"

docker run --rm --network host --pids-limit 2048 -v "$here/install.sh:/t/install.sh:ro" \
  -v "$here/scripts/try-release/inside.sh:/t/inside.sh:ro" -e "NEW=${new#v}" -e "OLD=${old#v}" \
  -e "OLD_API=http://127.0.0.1:$old_port" -e "NEW_API=http://127.0.0.1:$new_port" "$image" bash /t/inside.sh

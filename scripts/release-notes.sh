#!/usr/bin/env bash
# Prints what CHANGELOG.md says about one version: bash scripts/release-notes.sh 0.1.0-alpha.1
set -euo pipefail
cd "$(dirname "$0")/.."
notes=$(awk -v head="## [$1]" 'index($0, "## ") == 1 { on = index($0, head) == 1; next } /^\[[^]]*\]: / { next } on' CHANGELOG.md)
[ -n "${notes//[$'\n ']/}" ] || { echo "CHANGELOG.md says nothing about $1." >&2; exit 1; }
printf '%s\n' "$notes" | sed '/./,$!d'

#!/usr/bin/env bash
# Runs a check on GitHub. When it fails, what it said also stands on the pull request, so nobody has to open the long log.
# The check ends with the same number as without this script.
set -uo pipefail

log=$(mktemp)
trap 'rm -f "$log"' EXIT
"$@" 2>&1 | tee "$log"
code=${PIPESTATUS[0]}
[ "$code" -eq 0 ] && exit 0

# GitHub shows ten notes for a step and cuts long ones, so the text comes in eight short parts.
sed 's/\x1b\[[0-9;]*m//g' "$log" |
  grep -vE '^ *(Compiling|Checking|Downloading|Downloaded|Running|Fresh) |^test .* \.\.\. (ok|ignored)$|^ *$' |
  tail -c 24000 | tail -n 420 |
  awk -v title="$1 ${2:-}" '
    function say() { if (part != "") printf "::error title=%s (%d)::%s\n", title, ++count, part; part = "" }
    { gsub(/%/, "%25"); gsub(/\r/, "%0D"); if (length(part) + length($0) > 3200) say(); part = part $0 "%0A" }
    END { say() }'
exit "$code"

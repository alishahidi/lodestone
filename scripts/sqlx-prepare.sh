#!/usr/bin/env bash
# Regenerates .sqlx/ (offline query data) without sqlx-cli.
# Run after changing any SQL query or migration. Needs python3 (for sqlite3).
set -euo pipefail
cd "$(dirname "$0")/.."

db="target/sqlx-dev.db"
mkdir -p target
python3 - "$db" <<'PY'
import glob, os, sqlite3, sys
path = sys.argv[1]
if os.path.exists(path):
    os.remove(path)
conn = sqlite3.connect(path)
for f in sorted(glob.glob("migrations/*.sql")):
    conn.executescript(open(f, encoding="utf-8").read())
conn.commit()
PY

rm -rf .sqlx && mkdir .sqlx
# Force the query macros to re-run so every query is written out.
cargo clean -p lodestone-store --offline >/dev/null 2>&1 || cargo clean -p lodestone-store
DATABASE_URL="sqlite://$PWD/$db" SQLX_OFFLINE_DIR="$PWD/.sqlx" cargo check -p lodestone-store --all-targets
echo "Wrote $(ls .sqlx | wc -l) query files to .sqlx/"

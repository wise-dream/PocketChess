#!/usr/bin/env bash
# Start a LOCAL release server on a free port with a fresh SQLite database, run the load harness
# against it, record server memory and CPU from /proc, then stop the server.
#
#   bench/run.sh <label> [harness args...]
#   bench/run.sh n10  --games 10  --plies 40 --reconnect 10 --seed 1
#   bench/run.sh n100 --games 100 --plies 40 --reconnect 50 --seed 1
#
# DB_DIR=/dev/shm/x puts the database on tmpfs (isolates fsync cost). Results go to bench/results/.
set -euo pipefail
LABEL=${1:?label}; shift
ROOT=$(cd "$(dirname "$0")/.." && pwd)
OUT=$ROOT/bench/results; mkdir -p "$OUT"
OWN_DIR=; [ -n "${DB_DIR:-}" ] || { DB_DIR=$(mktemp -d); OWN_DIR=$DB_DIR; }; mkdir -p "$DB_DIR"
DB=$DB_DIR/bench-$LABEL-$$.db

cargo build --release --locked -p pocket-chess-server --manifest-path "$ROOT/Cargo.toml"
cargo build --release --locked --manifest-path "$ROOT/bench/loadtest/Cargo.toml"
SERVER=$ROOT/target/release/pocket-chess-server
HARNESS=$ROOT/bench/loadtest/target/release/pocketchess-loadtest
PORT=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1]); s.close()')

# TRUST_PROXY lets each simulated client carry its own X-Forwarded-For address, so the per-IP
# connection and sign-up limits do not throttle the benchmark itself.
POCKET_BIND=127.0.0.1:$PORT POCKET_DB=$DB POCKET_TRUST_PROXY=1 RUST_LOG=warn "$SERVER" >"$OUT/$LABEL.server.log" 2>&1 &
SPID=$!
trap 'kill -TERM $SPID 2>/dev/null || true; wait $SPID 2>/dev/null || true; rm -f "$DB" "$DB-wal" "$DB-shm"; [ -z "$OWN_DIR" ] || rmdir "$OWN_DIR" 2>/dev/null || true' EXIT
for _ in $(seq 50); do curl -fsS "http://127.0.0.1:$PORT/health" >/dev/null 2>&1 && break; sleep 0.1; done
sleep 2
{
  echo "date=$(date -u +%FT%TZ) commit=$(git -C "$ROOT" rev-parse --short HEAD) rustc=\"$(rustc --version)\""
  echo "cpu=\"$(lscpu | sed -n 's/^Model name: *//p')\" threads=$(nproc) kernel=$(uname -r) db_dir=$DB_DIR"
  echo "args=$*"
  echo "server idle $(grep VmRSS /proc/$SPID/status)"
} | tee "$OUT/$LABEL.meta.txt"
"$HARNESS" --url "ws://127.0.0.1:$PORT/ws" --pid "$SPID" --xff "$@" >"$OUT/$LABEL.json" 2>"$OUT/$LABEL.stderr.txt"
cat "$OUT/$LABEL.json"

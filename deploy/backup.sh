#!/bin/sh
# Online, consistent backup of the SQLite database from the running container.
# Usage: ./backup.sh [output-dir]   (run from deploy/)
set -eu
OUT="${1:-./backups}"
mkdir -p "$OUT"
STAMP=$(date -u +%Y%m%d-%H%M%S)
# The server image has no sqlite3 binary, so use a throwaway container with it.
VOL=$(docker compose ps -q server | xargs docker inspect -f '{{range .Mounts}}{{if eq .Destination "/data"}}{{.Name}}{{end}}{{end}}')
docker run --rm -v "$VOL":/data:ro -v "$(cd "$OUT" && pwd)":/out alpine:3 \
  sh -c "apk add --no-cache sqlite >/dev/null && sqlite3 /data/pocket-chess.db \".backup '/out/pocket-chess-$STAMP.db'\""
echo "backup written: $OUT/pocket-chess-$STAMP.db"

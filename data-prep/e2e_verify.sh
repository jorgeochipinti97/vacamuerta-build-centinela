#!/usr/bin/env bash
set -euo pipefail

cd backend
PORT=8080 ./target/debug/nexocert-backend > /tmp/nexocert_backend_e2e.log 2>&1 &
BACK_PID=$!
trap 'kill $BACK_PID 2>/dev/null || true' EXIT

for _ in $(seq 1 30); do
  if curl -sf http://127.0.0.1:8080/health > /dev/null; then
    break
  fi
  sleep 0.2
done

echo "=== /api/capabilities ==="
curl -sf http://127.0.0.1:8080/api/capabilities; echo
echo "=== /api/ingest/file (CSV batch) ==="
curl -sf -F "file=@../data-prep/lote_ejemplo.csv" http://127.0.0.1:8080/api/ingest/file; echo
echo "=== /api/reclamo/send ==="
curl -sf -X POST http://127.0.0.1:8080/api/reclamo/send \
  -H "Content-Type: application/json" \
  -d '{"oc_id":"OC-9041"}' | head -c 350; echo
echo "=== /api/reset ==="
curl -sf -X POST http://127.0.0.1:8080/api/reset; echo

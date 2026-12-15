#!/bin/sh
# Starts an installed launcher as an MCP server (no screen needed), asks it to start a session
# and list its tools, and checks it answered. Usage: mcp-check.sh <command to start the launcher>
set -e
out="$(mktemp)"
printf '%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"platform-tests","version":"1"}}}' \
  '{"jsonrpc":"2.0","id":2,"method":"tools/list"}' \
  | "$@" --mcp > "$out"
cat "$out"
grep -q '"protocolVersion"' "$out"
grep -q '"install_app"' "$out"
echo "$(date +%H:%M:%S) ok: the installed launcher started and answered"
rm -f "$out"

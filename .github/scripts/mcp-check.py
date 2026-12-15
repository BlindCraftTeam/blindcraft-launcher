"""Starts an installed launcher as an MCP server with its input and output piped straight to it,
as MCP clients start it, asks it to start a session and list its tools, and checks it answered.
Usage: python mcp-check.py <program> [more arguments before --mcp]"""
import subprocess
import sys
import time

ask = (
    '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18",'
    '"capabilities":{},"clientInfo":{"name":"platform-tests","version":"1"}}}\n'
    '{"jsonrpc":"2.0","id":2,"method":"tools/list"}\n'
)
done = subprocess.run(sys.argv[1:] + ["--mcp"], input=ask, capture_output=True, text=True, timeout=60)
print(done.stdout)
print(done.stderr, file=sys.stderr)
if '"protocolVersion"' in done.stdout and '"install_app"' in done.stdout:
    print(time.strftime("%H:%M:%S"), "ok: the installed launcher started and answered")
    sys.exit(0)
print(time.strftime("%H:%M:%S"), "NOT AS IT SHOULD BE: the installed launcher didn't answer")
sys.exit(1)

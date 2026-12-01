"""Uses a native app on the agent's desktop through its computer-use MCP server.

`test-desktop-app.py <servers.json> <file> <log>`: the text editor the image
ships (Mousepad) is open on `<file>`, started with only the environment the
agent gives its children, writing to `<log>`. It finds the editor among the
windows and its text area and File menu in the accessibility tree (so the
app joined the desktop's AT-SPI bus), clicks the text area through the tree,
types a line, saves with Ctrl+S, and checks the file on disk.
"""
import json
import os
import subprocess
import sys
import time

servers, path, log = sys.argv[1:4]
server = json.load(open(servers))["computer-use-linux"]
process = subprocess.Popen(
    [server["command"], *server["args"]],
    stdin=subprocess.PIPE,
    stdout=subprocess.PIPE,
    env={**os.environ, **server["env"]},
    text=True,
)
ids = iter(range(1, 1_000_000))


def call(method, params):
    request_id = next(ids)
    process.stdin.write(json.dumps({"jsonrpc": "2.0", "id": request_id, "method": method, "params": params}) + "\n")
    process.stdin.flush()
    while True:
        message = json.loads(process.stdout.readline())
        if message.get("id") == request_id:
            if "error" in message:
                raise SystemExit(f"{method} failed: {message['error']}")
            return message["result"]


def tool(name, arguments):
    result = call("tools/call", {"name": name, "arguments": arguments})
    if result.get("isError"):
        raise SystemExit(f"{name} {json.dumps(arguments)} failed: {text(result)[:2000]}")
    return result


def text(result):
    return "\n".join(block["text"] for block in result["content"] if block["type"] == "text")


def until(what, check, seconds=60):
    """Polls `check` until it returns something; a tool error is one more try."""
    deadline = time.monotonic() + seconds
    last = None
    while True:
        try:
            found = check()
        except (SystemExit, OSError) as error:
            found, last = None, error
        if found:
            return found
        if time.monotonic() > deadline:
            started = open(log).read()[-2000:] if os.path.exists(log) else ""
            raise SystemExit(f"timed out waiting for {what}" + (f" (last error: {last})" if last else "") + f"\nthe editor's output:\n{started}")
        time.sleep(0.5)


call("initialize", {
    "protocolVersion": "2025-06-18",
    "capabilities": {},
    "clientInfo": {"name": "macro-box-desktop-test", "version": "0"},
})
process.stdin.write(json.dumps({"jsonrpc": "2.0", "method": "notifications/initialized"}) + "\n")
process.stdin.flush()

name = os.path.basename(path)
until("the editor's window", lambda: name in text(tool("list_windows", {})))
def editor_tree():
    state = json.loads(text(tool("get_app_state", {"title": name, "interactive_only": False, "include_screenshot": False})))
    nodes = state.get("accessibility_tree") or []
    roles = {node.get("role") for node in nodes}
    names = {node.get("name") for node in nodes}
    return state if "text" in roles and "File" in names else None


state = until("the editor's text area and File menu in the accessibility tree", editor_tree)
print("native app: the editor's text area and File menu are in the accessibility tree")
target = {"role": "text", "window_title": name}
if state.get("snapshot_id"):
    target["snapshot_id"] = state["snapshot_id"]
tool("click", target)
line = "written by the desktop tools"
tool("type_text", {"text": line, "title": name})
tool("press_key", {"key": "Ctrl+S", "title": name})
until("the file to be saved", lambda: line in open(path).read())
print(f"native app: typed into the editor and saved {name}")

process.terminate()

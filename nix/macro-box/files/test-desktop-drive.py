"""Drives the agent's desktop through its computer-use MCP server, as the agent would.

`test-desktop-drive.py <servers.json> <page url> <file>` starts the
`computer-use-linux` entry over stdio, then:

1. focuses Chromium's address bar with Ctrl+L, types the page's URL and
   presses Enter: the browser's own chrome, which no page script reaches;
2. clicks the page's file input through its AT-SPI tree, which opens the
   system's file picker (Chromium's GTK dialog), finds that dialog among the
   windows, and picks the file by keys (the dialog has no accessibility
   tree): Ctrl+L, the file's path, Alt+O.

Each result is checked through Chromium's DevTools (the page's URL, then
the title the page sets from the file it got), not through the tool that
acted.
"""
import json
import os
import subprocess
import sys
import time
import urllib.request

servers, page, path = sys.argv[1:4]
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
    """Polls `check` until it returns something; a tool error or an unreachable DevTools is one more try."""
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
            raise SystemExit(f"timed out waiting for {what}" + (f" (last error: {last})" if last else ""))
        time.sleep(0.5)


def pages():
    with urllib.request.urlopen("http://127.0.0.1:9223/json/list", timeout=5) as response:
        return [target for target in json.load(response) if target.get("type") == "page"]


def windows():
    return text(tool("list_windows", {}))


call("initialize", {
    "protocolVersion": "2025-06-18",
    "capabilities": {},
    "clientInfo": {"name": "macro-box-desktop-test", "version": "0"},
})
process.stdin.write(json.dumps({"jsonrpc": "2.0", "method": "notifications/initialized"}) + "\n")
process.stdin.flush()

until("Chromium's window", lambda: "chromium" in windows().lower())

# 1. The address bar.
tool("press_key", {"key": "Ctrl+L", "title": "Chromium"})
tool("type_text", {"text": page, "title": "Chromium"})
tool("press_key", {"key": "Return", "title": "Chromium"})
until("the page from the address bar", lambda: any(target["url"] == page for target in pages()))
print("address bar: opened the page")

# A plain pointer click at a point on the page (not an accessibility
# action): it goes through xdotool only when the server knows the session
# is X11, and fails ("ydotool executable was not found") otherwise.
clicked = text(tool("click", {"x": 960, "y": 700}))
assert "xdotool" in clicked, clicked[:2000]
print("pointer: a click at a point went through xdotool")

# 2. The system file picker, opened from the page's file input.
upload_window = "Desktop upload proof"


def file_input():
    state = json.loads(text(tool("get_app_state", {
        "title": upload_window,
        "interactive_only": True,
        "include_screenshot": False,
        "max_tree_bytes": 0,
    })))
    snapshot = state.get("snapshot_id")
    if not snapshot:
        raise SystemExit(state.get("accessibility_error") or state["message"])
    # Chromium's toolbar can fill the inline result before the page's
    # controls. Search the cached snapshot, which also contains those nodes.
    page = json.loads(text(tool("get_tree_page", {
        "snapshot_id": snapshot,
        "query": "Proof file",
        "role": "button",
    })))
    if not page["nodes"]:
        raise SystemExit(f"{state['message']} {page['message']}")
    return snapshot, page["nodes"][0]["index"]


snapshot, file_button = until("the file input in Chromium's tree", file_input)
tool("click", {"snapshot_id": snapshot, "element_index": file_button, "window_title": upload_window})


def titles():
    listed = json.loads(windows())
    return [window.get("title") or "" for window in listed.get("windows", [])]


picker = until("the file picker's window", lambda: next(
    (title for title in titles() if "open file" in title.lower()), None))
print(f"file picker: its window is {picker!r}")
# Chromium's GTK dialog is not on the accessibility bus, so it is driven by
# keys: the location entry, the full path, then the Open button's mnemonic
# (Return in the location entry doesn't confirm this dialog).
tool("press_key", {"key": "Ctrl+L", "title": picker})
tool("type_text", {"text": path, "title": picker})
tool("press_key", {"key": "Alt+O", "title": picker})
until("the file picker to close", lambda: picker not in titles())
size = os.path.getsize(path)
picked = f"picked {os.path.basename(path)} {size}"
until("the page to get the file", lambda: any(target["title"] == picked for target in pages()))
print(f"file picker: the page got {os.path.basename(path)}")

process.terminate()

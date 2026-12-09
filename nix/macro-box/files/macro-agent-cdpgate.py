"""The agent's browser DevTools, behind a gate that refuses input while a person drives.

The agent teammate's Chromium serves DevTools on loopback port 9224, which
the firewall closes to the agent's group. This gate, as the display gate's
user, listens on 9223 (the agent's `MUPPET_BROWSER_CDP_URL`) and relays every
connection to it: HTTP (`/json/...`) and DevTools WebSockets.

While a person drives the agent's screen (`/run/macro-agent-screen/driver`,
see `macro_agent_gate.py`), it answers each DevTools call whose method is in
the `Input` domain itself, with a DevTools error carrying the call's `id`
and `sessionId`, and never sends it on: so a script's `page.click` doesn't
reach the page the person uses, as the display gate stops `xdotool`. Every
other method passes, so the agent can still read pages and take
screenshots. Script a page runs (`Runtime.evaluate` of `el.click()`) is not
input and still runs.

It drops `Sec-WebSocket-Extensions` from the upgrade, so frames are never
compressed and it can read them. A connection it can't follow (a compressed
or malformed frame, or a call to refuse on a connection whose answers it
couldn't frame) is closed rather than passed. It fails closed like the
display gate: when it can't tell whether a person drives, it refuses input.

Pure Python standard library. `python3 macro-agent-cdpgate.py --listen
HOST:PORT --upstream HOST:PORT --driver PATH`.
"""

import argparse
import asyncio
import json
import os
import struct
import sys

# The shared driver state, beside this file (`-I` leaves the script's directory off the path).
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from macro_agent_gate import Driver, log  # noqa: E402

READ_CHUNK = 64 * 1024
# A request or response head larger than this is not DevTools'.
MAX_HEAD = 64 * 1024
CONTINUATION, TEXT, CLOSE = 0x0, 0x1, 0x8
REFUSED_CODE = -32000
REFUSED_MESSAGE = (
    "A person is using this computer: input is refused until they hand it back."
)


class Closed(Exception):
    """The connection can't be followed safely: close it."""


def split_head(buffer: bytearray) -> bytes | None:
    """An HTTP head off the front of `buffer`, or None until it is whole."""
    end = buffer.find(b"\r\n\r\n")
    if end < 0:
        if len(buffer) > MAX_HEAD:
            raise Closed("head too large")
        return None
    head = bytes(buffer[: end + 4])
    del buffer[: end + 4]
    return head


def header(head: bytes, name: bytes) -> bytes | None:
    for line in head.split(b"\r\n")[1:]:
        key, _, value = line.partition(b":")
        if key.strip().lower() == name:
            return value.strip()
    return None


def without_extensions(head: bytes) -> bytes:
    """The upgrade request without `Sec-WebSocket-Extensions`, so frames stay uncompressed."""
    lines = head.split(b"\r\n")
    kept = [
        line
        for line in lines
        if line.partition(b":")[0].strip().lower() != b"sec-websocket-extensions"
    ]
    return b"\r\n".join(kept)


def is_upgrade(head: bytes) -> bool:
    return (header(head, b"upgrade") or b"").lower() == b"websocket"


def content_length(head: bytes) -> int:
    value = header(head, b"content-length")
    if value is None:
        if header(head, b"transfer-encoding") is not None:
            raise Closed("chunked body")
        return 0
    try:
        return int(value)
    except ValueError as error:
        raise Closed("bad content length") from error


def split_frame(buffer: bytearray) -> tuple[int, bool, bytes, bytes] | None:
    """(opcode, fin, raw frame, unmasked payload) off the front of `buffer`, or None until it is whole."""
    if len(buffer) < 2:
        return None
    first, second = buffer[0], buffer[1]
    if first & 0x70:
        raise Closed("compressed or extended frame")
    length = second & 0x7F
    offset = 2
    if length == 126:
        if len(buffer) < 4:
            return None
        (length,) = struct.unpack(">H", buffer[2:4])
        offset = 4
    elif length == 127:
        if len(buffer) < 10:
            return None
        (length,) = struct.unpack(">Q", buffer[2:10])
        offset = 10
    mask = b""
    if second & 0x80:
        if len(buffer) < offset + 4:
            return None
        mask = bytes(buffer[offset : offset + 4])
        offset += 4
    if len(buffer) < offset + length:
        return None
    raw = bytes(buffer[: offset + length])
    payload = bytes(buffer[offset : offset + length])
    if mask and length:
        key = (mask * (length // 4 + 1))[:length]
        payload = (int.from_bytes(payload, "big") ^ int.from_bytes(key, "big")).to_bytes(length, "big")
    del buffer[: offset + length]
    return first & 0x0F, bool(first & 0x80), raw, payload


def server_frame(payload: bytes) -> bytes:
    """One unmasked, final text frame, as the browser would send it."""
    length = len(payload)
    if length < 126:
        head = struct.pack(">BB", 0x80 | TEXT, length)
    elif length < 1 << 16:
        head = struct.pack(">BBH", 0x80 | TEXT, 126, length)
    else:
        head = struct.pack(">BBQ", 0x80 | TEXT, 127, length)
    return head + payload


def refusal(message: bytes) -> bytes | None:
    """The error to answer for a call that makes input; None for any other message."""
    try:
        call = json.loads(message)
    except ValueError:
        return None
    if not isinstance(call, dict):
        return None
    method = call.get("method")
    if not isinstance(method, str) or not method.startswith("Input."):
        return None
    answer: dict = {"error": {"code": REFUSED_CODE, "message": REFUSED_MESSAGE}}
    if "id" in call:
        answer["id"] = call["id"]
    if "sessionId" in call:
        answer["sessionId"] = call["sessionId"]
    return json.dumps(answer).encode()


class ToBrowser:
    """The client's half: HTTP requests, then a WebSocket's frames, gated message by message."""

    def __init__(self):
        self.buffer = bytearray()
        self.websocket = False
        self.body_left = 0
        # A message's frames held until its last one says whether it passes.
        self.message: list[bytes] = []
        self.message_text = bytearray()

    def feed(self, data: bytes, driving) -> tuple[bytes, list[bytes]]:
        """What goes on to the browser for `data`, and the answers owed to the client."""
        self.buffer += data
        out = bytearray()
        answers: list[bytes] = []
        while True:
            if self.body_left:
                taken = bytes(self.buffer[: self.body_left])
                del self.buffer[: len(taken)]
                self.body_left -= len(taken)
                out += taken
                if self.body_left:
                    break
            if not self.websocket:
                head = split_head(self.buffer)
                if head is None:
                    break
                if is_upgrade(head):
                    out += without_extensions(head)
                    self.websocket = True
                else:
                    out += head
                    self.body_left = content_length(head)
                continue
            frame = split_frame(self.buffer)
            if frame is None:
                break
            opcode, fin, raw, payload = frame
            if opcode >= CLOSE:
                # Control frames may come between a message's frames.
                out += raw
                continue
            if opcode != CONTINUATION and self.message:
                raise Closed("a message began inside another")
            self.message.append(raw)
            self.message_text += payload
            if not fin:
                continue
            text = bytes(self.message_text)
            frames, self.message, self.message_text = self.message, [], bytearray()
            answer = refusal(text) if driving() else None
            if answer is None:
                out += b"".join(frames)
            else:
                answers.append(answer)
        return bytes(out), answers


class ToClient:
    """The browser's half: responses, then frames, so an answer goes in only between messages."""

    def __init__(self):
        self.buffer = bytearray()
        self.websocket = False
        self.body_left = 0
        # Bytes it can't frame (a response with no length) pass raw; nothing goes in then.
        self.raw = False
        self.in_message = False
        self.owed: list[bytes] = []

    def feed(self, data: bytes) -> bytes:
        self.buffer += data
        out = bytearray()
        while True:
            if self.raw:
                out += self.buffer
                self.buffer.clear()
                break
            if self.body_left:
                taken = bytes(self.buffer[: self.body_left])
                del self.buffer[: len(taken)]
                self.body_left -= len(taken)
                out += taken
                if self.body_left:
                    break
            if not self.websocket:
                head = split_head(self.buffer)
                if head is None:
                    break
                out += head
                if head.split(b" ", 2)[1:2] == [b"101"]:
                    self.websocket = True
                elif header(head, b"content-length") is not None:
                    self.body_left = content_length(head)
                else:
                    self.raw = True
                continue
            out += self.flush()
            frame = split_frame(self.buffer)
            if frame is None:
                break
            opcode, fin, raw, _ = frame
            out += raw
            if opcode < CLOSE:
                self.in_message = not fin
        out += self.flush()
        return bytes(out)

    def owe(self, answers: list[bytes]) -> bytes:
        """What to send the client now for `answers`: at once between messages, else after the current one
        (or once the browser has answered the upgrade)."""
        if answers and self.raw:
            raise Closed("an answer owed where frames can't be followed")
        self.owed += answers
        return self.flush()

    def flush(self) -> bytes:
        if not self.websocket or self.in_message or not self.owed:
            return b""
        owed, self.owed = self.owed, []
        return b"".join(server_frame(answer) for answer in owed)


async def relay(
    reader: asyncio.StreamReader,
    writer: asyncio.StreamWriter,
    host: str,
    port: int,
    driver: Driver,
) -> None:
    try:
        up_reader, up_writer = await asyncio.open_connection(host, port)
    except OSError:
        writer.close()
        return
    to_browser, to_client = ToBrowser(), ToClient()
    # Both halves write to the client: one at a time, whole frames only.
    lock = asyncio.Lock()

    async def from_client() -> None:
        while data := await reader.read(READ_CHUNK):
            out, answers = to_browser.feed(data, driver.driving)
            if out:
                up_writer.write(out)
                await up_writer.drain()
            if answers:
                log(f"refused {len(answers)} input call(s) while a person drives")
                async with lock:
                    writer.write(to_client.owe(answers))
                    await writer.drain()

    async def from_browser() -> None:
        while data := await up_reader.read(READ_CHUNK):
            async with lock:
                writer.write(to_client.feed(data))
                await writer.drain()

    tasks = [asyncio.create_task(from_client()), asyncio.create_task(from_browser())]
    try:
        done, _ = await asyncio.wait(tasks, return_when=asyncio.FIRST_COMPLETED)
        for task in done:
            error = task.exception()
            if isinstance(error, Closed):
                log(f"closed a DevTools connection it can't follow: {error}")
    finally:
        for task in tasks:
            task.cancel()
        writer.close()
        up_writer.close()


async def serve(listen_host: str, listen_port: int, host: str, port: int, driver: Driver) -> None:
    server = await asyncio.start_server(
        lambda reader, writer: relay(reader, writer, host, port, driver),
        listen_host,
        listen_port,
    )
    async with server:
        await server.serve_forever()


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--listen", required=True)
    parser.add_argument("--upstream", required=True)
    parser.add_argument("--driver", required=True)
    arguments = parser.parse_args()
    listen_host, listen_port = arguments.listen.rsplit(":", 1)
    host, port = arguments.upstream.rsplit(":", 1)
    asyncio.run(serve(listen_host, int(listen_port), host, int(port), Driver(arguments.driver)))


if __name__ == "__main__":
    main()

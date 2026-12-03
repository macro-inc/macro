"""The agent's display, behind a gate that only lets it act while it may.

The agent teammate's Xvnc listens on loopback TCP only (display :11, port
6011), which the firewall closes to the agent's group, as it closes macro's
VNC and DevTools ports. This broker, as its own user, is the one thing on the
agent's X socket (`/tmp/.X11-unix/X1` in the agent's private /tmp): every X
client of the agent (its browser, the desktop tools, a Bash command's
`xdotool`) goes through it.

While a person drives the agent's screen (the harness writes the driver file
`/run/macro-agent-screen/driver`, which the agent's sandbox can't see, before
the take-over counts), it turns every request that makes input into a
NoOperation of the same length: XTEST's FakeInput, the core SendEvent and
WarpPointer, and XInput's SendExtensionEvent and XIWarpPointer. Everything else passes byte for byte, so the agent can still
look (screenshots, accessibility), and the request's sequence number, which
the server's replies count by, stays the same.

It fails closed: when it can't tell (the driver file's directory is gone or
unreadable) it holds the agent's input back. It logs each change of state,
and each such error, on stderr (the journal).

Pure Python standard library: it runs from the image's python3 with no
packages. `python3 macro-agent-xgate.py --listen PATH --upstream HOST:PORT
--driver PATH`.
"""

import argparse
import asyncio
import os
import struct
import sys
import time

# Core requests that make input (X11 protocol, "Requests").
SEND_EVENT = 25
WARP_POINTER = 41
NO_OPERATION = 127
# XTEST's FakeInput minor opcode.
XTEST_FAKE_INPUT = 2
# XInput's minor opcodes that make input: XI 1's SendExtensionEvent and XI 2's
# XIWarpPointer.
XI_SEND_EXTENSION_EVENT = 31
XI_WARP_POINTER = 41
QUERY_EXTENSION = 98
# How long a read of the driver file is trusted: a take-over is seen within this.
DRIVER_FRESH_SECONDS = 0.1
READ_CHUNK = 64 * 1024


def pad(length: int) -> int:
    return (4 - length % 4) % 4


def setup_length(head: bytes) -> int | None:
    """The whole connection setup's length from its first 12 bytes."""
    if len(head) < 12:
        return None
    order = "<" if head[0:1] == b"l" else ">"
    name, data = struct.unpack(order + "HH", head[6:10])
    return 12 + name + pad(name) + data + pad(data)


class Requests:
    """Frames a client's requests after its setup, and gates the ones that make input."""

    def __init__(self, xtest: int | None, xinput: int | None = None):
        self.xtest = xtest
        self.xinput = xinput
        self.order: str | None = None
        self.setup_done = False
        self.buffer = b""

    def makes_input(self, request: bytes) -> bool:
        opcode = request[0]
        if opcode in (SEND_EVENT, WARP_POINTER):
            return True
        if self.xtest is not None and opcode == self.xtest:
            return request[1] == XTEST_FAKE_INPUT
        if self.xinput is not None and opcode == self.xinput:
            return request[1] in (XI_SEND_EXTENSION_EVENT, XI_WARP_POINTER)
        return False

    def feed(self, data: bytes, driving: bool) -> bytes:
        """What goes on to the server for `data` from the client."""
        self.buffer += data
        out = bytearray()
        if not self.setup_done:
            length = setup_length(self.buffer)
            if length is None or len(self.buffer) < length:
                return bytes(out)
            self.order = "<" if self.buffer[0:1] == b"l" else ">"
            out += self.buffer[:length]
            self.buffer = self.buffer[length:]
            self.setup_done = True
        while len(self.buffer) >= 4:
            (units,) = struct.unpack(self.order + "H", self.buffer[2:4])
            header = 4
            if units == 0:
                # BIG-REQUESTS: the length follows, in 4-byte units.
                if len(self.buffer) < 8:
                    break
                (units,) = struct.unpack(self.order + "I", self.buffer[4:8])
                header = 8
            length = units * 4
            if length < header or len(self.buffer) < length:
                if length < header:
                    raise ValueError("bad request length")
                break
            request = bytearray(self.buffer[:length])
            self.buffer = self.buffer[length:]
            if driving and self.makes_input(request):
                request[0] = NO_OPERATION
            out += request
        return bytes(out)


def log(message: str) -> None:
    print(message, file=sys.stderr, flush=True)


class Driver:
    """Whether a person drives, from the harness's file, read at most every DRIVER_FRESH_SECONDS.

    Only a missing file in a directory that is there means nobody drives;
    anything else holds the agent's input back.
    """

    def __init__(self, path: str):
        self.path = path
        self.checked = float("-inf")
        self.value = True
        # What was last logged: "driving", "not driving" or an error's name.
        self.state: str | None = None

    def read(self) -> tuple[bool, str]:
        try:
            os.stat(self.path)
            return True, "driving"
        except FileNotFoundError:
            pass
        except OSError as error:
            return True, type(error).__name__
        try:
            os.stat(os.path.dirname(self.path))
            return False, "not driving"
        except OSError as error:
            return True, type(error).__name__

    def driving(self) -> bool:
        now = time.monotonic()
        if now - self.checked >= DRIVER_FRESH_SECONDS:
            self.value, state = self.read()
            self.checked = now
            if state != self.state:
                self.state = state
                if state == "driving":
                    log("a person drives: the agent's input is held")
                elif state == "not driving":
                    log("nobody drives: the agent's input passes")
                else:
                    log(f"can't read the driver state ({state}): the agent's input is held")
        return self.value


async def query_extensions(host: str, port: int, names: list[bytes]) -> list[int | None]:
    """Each extension's major opcode on the server, or None where it has none."""
    reader, writer = await asyncio.open_connection(host, port)
    try:
        writer.write(struct.pack("<cxHHHHxx", b"l", 11, 0, 0, 0))
        head = await reader.readexactly(8)
        if head[0] != 1:
            raise RuntimeError("the display refused the broker")
        (extra,) = struct.unpack("<H", head[6:8])
        await reader.readexactly(extra * 4)
        for name in names:
            request = struct.pack("<BxHHxx", QUERY_EXTENSION, 2 + (len(name) + pad(len(name))) // 4, len(name))
            writer.write(request + name + b"\0" * pad(len(name)))
        majors = []
        for _ in names:
            reply = await reader.readexactly(32)
            present, major = reply[8], reply[9]
            majors.append(major if present else None)
        return majors
    finally:
        writer.close()


async def pump(reader: asyncio.StreamReader, writer: asyncio.StreamWriter, change=None) -> None:
    try:
        while data := await reader.read(READ_CHUNK):
            writer.write(change(data) if change else data)
            await writer.drain()
    finally:
        writer.close()


async def serve(listen: str, host: str, port: int, driver: Driver) -> None:
    xtest, xinput = await query_extensions(host, port, [b"XTEST", b"XInputExtension"])

    async def client(reader: asyncio.StreamReader, writer: asyncio.StreamWriter) -> None:
        try:
            up_reader, up_writer = await asyncio.open_connection(host, port)
        except OSError:
            writer.close()
            return
        requests = Requests(xtest, xinput)
        await asyncio.gather(
            pump(reader, up_writer, lambda data: requests.feed(data, driver.driving())),
            pump(up_reader, writer),
            return_exceptions=True,
        )

    os.makedirs(os.path.dirname(listen), exist_ok=True)
    try:
        os.unlink(listen)
    except FileNotFoundError:
        pass
    server = await asyncio.start_unix_server(client, path=listen)
    # Every client of the agent's display connects as the agent.
    os.chmod(listen, 0o777)
    async with server:
        await server.serve_forever()


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--listen", required=True)
    parser.add_argument("--upstream", required=True)
    parser.add_argument("--driver", required=True)
    arguments = parser.parse_args()
    host, port = arguments.upstream.rsplit(":", 1)
    asyncio.run(serve(arguments.listen, host, int(port), Driver(arguments.driver)))


if __name__ == "__main__":
    main()

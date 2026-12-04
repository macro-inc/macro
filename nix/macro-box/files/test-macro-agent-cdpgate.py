"""Tests of the agent browser's DevTools gate (`macro-agent-cdpgate.py`): how it
follows HTTP and WebSocket frames both ways, which calls it refuses while a
person drives, and a real round trip through it to a stand-in browser.

`python3 -I test-macro-agent-cdpgate.py <path of macro-agent-cdpgate.py>`
"""

import asyncio
import importlib.util
import json
import os
import struct
import sys
import tempfile
import unittest

spec = importlib.util.spec_from_file_location("cdpgate", sys.argv.pop(1))
cdpgate = importlib.util.module_from_spec(spec)
spec.loader.exec_module(cdpgate)

UPGRADE = (
    b"GET /devtools/browser/abc HTTP/1.1\r\n"
    b"Host: 127.0.0.1:9223\r\n"
    b"Upgrade: websocket\r\n"
    b"Connection: Upgrade\r\n"
    b"Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n"
    b"Sec-WebSocket-Extensions: permessage-deflate; client_max_window_bits\r\n"
    b"Sec-WebSocket-Version: 13\r\n\r\n"
)
SWITCHED = b"HTTP/1.1 101 WebSocket Protocol Handshake\r\nUpgrade: WebSocket\r\nConnection: Upgrade\r\n\r\n"
MASK = b"\x01\x02\x03\x04"


def client_frame(payload: bytes, opcode=cdpgate.TEXT, fin=True) -> bytes:
    length = len(payload)
    first = (0x80 if fin else 0) | opcode
    if length < 126:
        head = struct.pack(">BB", first, 0x80 | length)
    elif length < 1 << 16:
        head = struct.pack(">BBH", first, 0x80 | 126, length)
    else:
        head = struct.pack(">BBQ", first, 0x80 | 127, length)
    masked = bytes(byte ^ MASK[i % 4] for i, byte in enumerate(payload))
    return head + MASK + masked


def call(method: str, id=1, **extra) -> bytes:
    return json.dumps({"id": id, "method": method, "params": {}, **extra}).encode()


def frames_of(stream: bytes) -> list[bytes]:
    buffer, payloads = bytearray(stream), []
    while (frame := cdpgate.split_frame(buffer)) is not None:
        payloads.append(frame[3])
    return payloads


class ToBrowser(unittest.TestCase):
    def test_the_upgrade_loses_its_extensions_and_keeps_the_rest(self):
        out, answers = cdpgate.ToBrowser().feed(UPGRADE, lambda: False)
        self.assertNotIn(b"permessage-deflate", out)
        self.assertNotIn(b"Sec-WebSocket-Extensions", out)
        self.assertIn(b"Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n", out)
        self.assertTrue(out.endswith(b"\r\n\r\n"))
        self.assertEqual(answers, [])

    def test_while_nobody_drives_input_passes_byte_for_byte(self):
        frames = client_frame(call("Input.dispatchMouseEvent")) + client_frame(call("Page.navigate", 2))
        out, answers = cdpgate.ToBrowser().feed(UPGRADE + frames, lambda: False)
        self.assertTrue(out.endswith(frames))
        self.assertEqual(answers, [])

    def test_while_a_person_drives_input_is_answered_and_the_rest_passes(self):
        gate = cdpgate.ToBrowser()
        head, _ = gate.feed(UPGRADE, lambda: True)
        screenshot = client_frame(call("Page.captureScreenshot", 2, sessionId="s"))
        evaluate = client_frame(call("Runtime.evaluate", 4))
        stream = client_frame(call("Input.dispatchMouseEvent", 1, sessionId="s")) + screenshot + client_frame(call("Input.insertText", 3)) + evaluate
        out, answers = gate.feed(stream, lambda: True)
        self.assertEqual(out, screenshot + evaluate)
        self.assertEqual(
            [json.loads(answer) for answer in answers],
            [
                {"id": 1, "sessionId": "s", "error": {"code": cdpgate.REFUSED_CODE, "message": cdpgate.REFUSED_MESSAGE}},
                {"id": 3, "error": {"code": cdpgate.REFUSED_CODE, "message": cdpgate.REFUSED_MESSAGE}},
            ],
        )

    def test_a_fragmented_call_is_judged_whole_and_control_frames_between_pass(self):
        message = call("Input.dispatchKeyEvent", 7)
        ping = client_frame(b"", opcode=0x9)
        stream = (
            client_frame(message[:10], fin=False)
            + ping
            + client_frame(message[10:], opcode=cdpgate.CONTINUATION)
        )
        gate = cdpgate.ToBrowser()
        gate.feed(UPGRADE, lambda: True)
        out, answers = gate.feed(stream, lambda: True)
        self.assertEqual(out, ping)
        self.assertEqual(json.loads(answers[0])["id"], 7)

    def test_split_reads_and_long_frames_are_followed(self):
        big = call("Runtime.evaluate", 9, padding="x" * 70000)
        stream = UPGRADE + client_frame(big) + client_frame(call("Input.dispatchMouseEvent", 10))
        gate = cdpgate.ToBrowser()
        out, answers = bytearray(), []
        for i in range(0, len(stream), 1000):
            passed, owed = gate.feed(stream[i : i + 1000], lambda: True)
            out += passed
            answers += owed
        self.assertEqual(frames_of(bytes(out[out.index(b"\r\n\r\n") + 4 :])), [big])
        self.assertEqual([json.loads(answer)["id"] for answer in answers], [10])

    def test_http_requests_pass_and_a_compressed_frame_closes(self):
        get = b"GET /json/version HTTP/1.1\r\nHost: 127.0.0.1:9223\r\n\r\n"
        out, _ = cdpgate.ToBrowser().feed(get + get, lambda: True)
        self.assertEqual(out, get + get)
        gate = cdpgate.ToBrowser()
        gate.feed(UPGRADE, lambda: False)
        with self.assertRaises(cdpgate.Closed):
            gate.feed(bytes([0xC1, 0x80]) + MASK, lambda: False)


class ToClient(unittest.TestCase):
    def test_an_answer_waits_for_the_end_of_a_fragmented_message(self):
        gate = cdpgate.ToClient()
        out = gate.feed(SWITCHED + bytes([cdpgate.TEXT, 2]) + b"ab")
        self.assertEqual(gate.owe([b"{}"]), b"")
        out += gate.feed(bytes([0x80 | cdpgate.CONTINUATION, 1]) + b"c")
        self.assertTrue(out.endswith(cdpgate.server_frame(b"{}")))
        self.assertEqual(gate.owe([b"{}"]), cdpgate.server_frame(b"{}"))

    def test_an_answer_on_a_connection_it_cant_frame_closes_it(self):
        gate = cdpgate.ToClient()
        gate.feed(b"HTTP/1.1 200 OK\r\n\r\nstream")
        with self.assertRaises(cdpgate.Closed):
            gate.owe([b"{}"])


class RoundTrip(unittest.TestCase):
    def test_a_script_reaches_the_browser_through_the_gate(self):
        asyncio.run(self.round_trip())

    async def round_trip(self):
        received: list[bytes] = []
        got = asyncio.Event()

        async def browser(reader, writer):
            await reader.readuntil(b"\r\n\r\n")
            writer.write(SWITCHED)
            await writer.drain()
            buffer = bytearray()
            while data := await reader.read(4096):
                buffer += data
                while (frame := cdpgate.split_frame(buffer)) is not None:
                    received.append(frame[3])
                    answer = {"id": json.loads(frame[3])["id"], "result": {}}
                    writer.write(cdpgate.server_frame(json.dumps(answer).encode()))
                    await writer.drain()
                    got.set()

        server = await asyncio.start_server(browser, "127.0.0.1", 0)
        port = server.sockets[0].getsockname()[1]
        with tempfile.TemporaryDirectory() as directory:
            driver_path = os.path.join(directory, "driver")
            open(driver_path, "w").close()
            listener = await asyncio.start_server(
                lambda r, w: cdpgate.relay(r, w, "127.0.0.1", port, cdpgate.Driver(driver_path)),
                "127.0.0.1",
                0,
            )
            gate_port = listener.sockets[0].getsockname()[1]
            reader, writer = await asyncio.open_connection("127.0.0.1", gate_port)
            writer.write(UPGRADE + client_frame(call("Input.dispatchMouseEvent", 1)) + client_frame(call("Page.captureScreenshot", 2)))
            await writer.drain()
            self.assertIn(b" 101 ", await reader.readuntil(b"\r\n\r\n"))
            buffer, answers = bytearray(), []
            while len(answers) < 2:
                buffer += await asyncio.wait_for(reader.read(4096), 5)
                while (frame := cdpgate.split_frame(buffer)) is not None:
                    answers.append(json.loads(frame[3]))
            await asyncio.wait_for(got.wait(), 5)
            self.assertEqual([json.loads(message)["method"] for message in received], ["Page.captureScreenshot"])
            self.assertEqual(sorted(answer["id"] for answer in answers), [1, 2])
            self.assertIn("error", next(answer for answer in answers if answer["id"] == 1))
            writer.close()
            listener.close()
        server.close()


if __name__ == "__main__":
    unittest.main(verbosity=2)

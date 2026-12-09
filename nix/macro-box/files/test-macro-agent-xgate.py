"""Tests of the agent display's gate (`macro-agent-xgate.py`): how it frames a
client's requests, which it turns into NoOperation while a person drives, and
a real round trip through it to a stand-in display.

`python3 test-macro-agent-xgate.py <path of macro-agent-xgate.py>`
"""

import asyncio
import importlib.util
import os
import struct
import sys
import tempfile
import unittest

spec = importlib.util.spec_from_file_location("xgate", sys.argv.pop(1))
xgate = importlib.util.module_from_spec(spec)
spec.loader.exec_module(xgate)

XTEST = 132
XINPUT = 131


def setup(order=b"l", name=b"", data=b""):
    endian = "<" if order == b"l" else ">"
    head = order + b"\0" + struct.pack(endian + "HHHHxx", 11, 0, len(name), len(data))
    return head + name + b"\0" * xgate.pad(len(name)) + data + b"\0" * xgate.pad(len(data))


def request(opcode, minor=0, body=b"", order="<"):
    body = body + b"\0" * xgate.pad(len(body))
    return struct.pack(order + "BBH", opcode, minor, 1 + len(body) // 4) + body


def big_request(opcode, body, order="<"):
    body = body + b"\0" * xgate.pad(len(body))
    return struct.pack(order + "BBHI", opcode, 0, 0, 2 + len(body) // 4) + body


FAKE_INPUT = request(XTEST, xgate.XTEST_FAKE_INPUT, b"\x02\x26\0\0" + b"\0" * 32)
SEND_EVENT = request(xgate.SEND_EVENT, 0, b"\0" * 40)
# What a selection's owner sends the requestor (here Xvnc) after a copy: a
# SelectionNotify, at byte 12 of the request (byte 8 of its body).
SELECTION_NOTIFY = request(xgate.SEND_EVENT, 0, b"\0" * 8 + bytes([31]) + b"\0" * 31)
SENT_KEY_PRESS = request(xgate.SEND_EVENT, 0, b"\0" * 8 + bytes([2]) + b"\0" * 31)
WARP = request(xgate.WARP_POINTER, 0, b"\0" * 20)
GET_IMAGE = request(73, 2, b"\0" * 16)
XI_WARP = request(XINPUT, xgate.XI_WARP_POINTER, b"\0" * 32)
XI_SEND_EXTENSION_EVENT = request(XINPUT, xgate.XI_SEND_EXTENSION_EVENT, b"\0" * 40)
XI_QUERY_POINTER = request(XINPUT, 40, b"\0" * 8)


def opcodes(stream, skip):
    out, rest = [], stream[skip:]
    while rest:
        (units,) = struct.unpack("<H", rest[2:4])
        length = units * 4 if units else struct.unpack("<I", rest[4:8])[0] * 4
        out.append(rest[0])
        rest = rest[length:]
    return out


class Framing(unittest.TestCase):
    def test_while_nobody_drives_everything_passes_byte_for_byte(self):
        requests = xgate.Requests(XTEST)
        stream = setup(name=b"MIT-MAGIC-COOKIE-1", data=b"\1" * 16) + FAKE_INPUT + SEND_EVENT + WARP + GET_IMAGE
        self.assertEqual(requests.feed(stream, False), stream)

    def test_while_a_person_drives_input_becomes_no_operation_of_the_same_length(self):
        requests = xgate.Requests(XTEST)
        head = setup()
        stream = head + FAKE_INPUT + GET_IMAGE + SEND_EVENT + WARP
        passed = requests.feed(stream, True)
        self.assertEqual(len(passed), len(stream))
        self.assertEqual(
            opcodes(passed, len(head)),
            [xgate.NO_OPERATION, 73, xgate.NO_OPERATION, xgate.NO_OPERATION],
        )

    def test_while_a_person_drives_a_copy_still_reaches_the_display(self):
        # The person's Ctrl+C makes the browser own the clipboard; Xvnc asks
        # it for the text and the browser answers with a sent SelectionNotify,
        # which must pass for the copy to reach the person. A sent key press
        # is still held.
        requests = xgate.Requests(XTEST)
        head = setup()
        stream = head + SELECTION_NOTIFY + SENT_KEY_PRESS
        passed = requests.feed(stream, True)
        self.assertEqual(passed[len(head) : len(head) + len(SELECTION_NOTIFY)], SELECTION_NOTIFY)
        self.assertEqual(opcodes(passed, len(head)), [xgate.SEND_EVENT, xgate.NO_OPERATION])

    def test_other_xtest_requests_and_screenshots_still_pass(self):
        requests = xgate.Requests(XTEST)
        head = setup()
        version = request(XTEST, 0, b"\2\0\2\0")
        passed = requests.feed(head + version + GET_IMAGE, True)
        self.assertEqual(passed, head + version + GET_IMAGE)

    def test_split_reads_big_requests_and_msb_clients_are_framed(self):
        requests = xgate.Requests(XTEST)
        head = setup(order=b"B")
        big = big_request(18, b"x" * 70000, order=">")
        fake = request(XTEST, xgate.XTEST_FAKE_INPUT, b"\0" * 36, order=">")
        stream = head + big + fake
        passed = b"".join(requests.feed(stream[i : i + 7], True) for i in range(0, len(stream), 7))
        self.assertEqual(len(passed), len(stream))
        self.assertEqual(passed[: len(head) + len(big)], head + big)
        self.assertEqual(passed[len(head) + len(big)], xgate.NO_OPERATION)

    def test_xinput_warps_and_sent_events_are_gated_and_its_queries_pass(self):
        requests = xgate.Requests(XTEST, XINPUT)
        head = setup()
        stream = head + XI_WARP + XI_QUERY_POINTER + XI_SEND_EXTENSION_EVENT
        self.assertEqual(requests.feed(stream, False)[len(head) :], stream[len(head) :])
        requests = xgate.Requests(XTEST, XINPUT)
        passed = requests.feed(stream, True)
        self.assertEqual(len(passed), len(stream))
        self.assertEqual(opcodes(passed, len(head)), [xgate.NO_OPERATION, XINPUT, xgate.NO_OPERATION])

    def test_a_server_without_xtest_still_gates_the_core_requests(self):
        requests = xgate.Requests(None)
        head = setup()
        passed = requests.feed(head + request(XTEST, xgate.XTEST_FAKE_INPUT) + WARP, True)
        self.assertEqual(opcodes(passed, len(head)), [XTEST, xgate.NO_OPERATION])


class DriverFile(unittest.TestCase):
    def test_present_drives_absent_does_not(self):
        with tempfile.TemporaryDirectory() as directory:
            path = os.path.join(directory, "driver")
            driver = xgate.Driver(path)
            self.assertFalse(driver.driving())
            open(path, "w").close()
            driver.checked = float("-inf")
            self.assertTrue(driver.driving())

    def test_a_missing_directory_holds_the_input(self):
        with tempfile.TemporaryDirectory() as directory:
            driver = xgate.Driver(os.path.join(directory, "gone", "driver"))
            self.assertTrue(driver.driving())

    def test_an_unreadable_directory_holds_the_input(self):
        if os.geteuid() == 0:
            self.skipTest("root reads any directory")
        with tempfile.TemporaryDirectory() as directory:
            screen = os.path.join(directory, "screen")
            os.mkdir(screen, 0o000)
            try:
                self.assertTrue(xgate.Driver(os.path.join(screen, "driver")).driving())
            finally:
                os.chmod(screen, 0o700)

    def test_each_change_of_state_is_logged_once(self):
        with tempfile.TemporaryDirectory() as directory:
            path = os.path.join(directory, "driver")
            driver = xgate.Driver(path)
            logged = []
            gate = sys.modules["macro_agent_gate"]
            original = gate.log
            gate.log = logged.append
            try:
                for present in (False, False, True, True, False):
                    if present:
                        open(path, "w").close()
                    elif os.path.exists(path):
                        os.unlink(path)
                    driver.checked = float("-inf")
                    driver.driving()
            finally:
                gate.log = original
            self.assertEqual(len(logged), 3)
            self.assertIn("nobody drives", logged[0])
            self.assertIn("a person drives", logged[1])
            self.assertIn("nobody drives", logged[2])


class RoundTrip(unittest.TestCase):
    def test_a_client_reaches_the_display_through_the_gate(self):
        asyncio.run(self.round_trip())

    async def round_trip(self):
        received = bytearray()
        got = asyncio.Event()

        async def display(reader, writer):
            head = await reader.readexactly(12)
            await reader.readexactly(xgate.setup_length(head) - 12)
            # A success with no more data, then whatever comes is kept.
            writer.write(struct.pack("<BxHHH", 1, 11, 0, 0))
            await writer.drain()
            majors = {b"XTEST": XTEST, b"XInputExtension": XINPUT}
            while data := await reader.read(4096):
                # The gate's extension queries, before any client's request.
                while data[:1] == bytes([xgate.QUERY_EXTENSION]):
                    (units, length) = struct.unpack("<HH", data[2:6])
                    name = bytes(data[8 : 8 + length])
                    writer.write(struct.pack("<BxHIBB", 1, 1, 0, 1, majors[name]) + b"\0" * 22)
                    data = data[units * 4 :]
                await writer.drain()
                received.extend(data)
                if len(received) >= len(FAKE_INPUT) + len(XI_WARP) + len(GET_IMAGE):
                    got.set()

        server = await asyncio.start_server(display, "127.0.0.1", 0)
        port = server.sockets[0].getsockname()[1]
        with tempfile.TemporaryDirectory() as directory:
            listen = os.path.join(directory, ".X11-unix", "X1")
            driver_path = os.path.join(directory, "driver")
            open(driver_path, "w").close()
            gate = asyncio.create_task(xgate.serve(listen, "127.0.0.1", port, xgate.Driver(driver_path)))
            while not os.path.exists(listen):
                await asyncio.sleep(0.01)
            reader, writer = await asyncio.open_unix_connection(listen)
            writer.write(setup() + FAKE_INPUT + XI_WARP + GET_IMAGE)
            await writer.drain()
            self.assertEqual((await reader.readexactly(8))[0], 1)
            await asyncio.wait_for(got.wait(), 5)
            self.assertEqual(received[0], xgate.NO_OPERATION)
            self.assertEqual(received[len(FAKE_INPUT)], xgate.NO_OPERATION)
            self.assertEqual(bytes(received[len(FAKE_INPUT) + len(XI_WARP) :]), GET_IMAGE)
            writer.close()
            gate.cancel()
        server.close()


if __name__ == "__main__":
    unittest.main(verbosity=2)

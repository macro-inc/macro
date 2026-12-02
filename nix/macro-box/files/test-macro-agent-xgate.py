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
WARP = request(xgate.WARP_POINTER, 0, b"\0" * 20)
GET_IMAGE = request(73, 2, b"\0" * 16)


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
            driver.checked = 0.0
            self.assertTrue(driver.driving())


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
            while data := await reader.read(4096):
                if data[:1] == bytes([xgate.QUERY_EXTENSION]):
                    writer.write(struct.pack("<BxHIBB", 1, 1, 0, 1, XTEST) + b"\0" * 22)
                    await writer.drain()
                    continue
                received.extend(data)
                if len(received) >= len(FAKE_INPUT) + len(GET_IMAGE):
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
            writer.write(setup() + FAKE_INPUT + GET_IMAGE)
            await writer.drain()
            self.assertEqual((await reader.readexactly(8))[0], 1)
            await asyncio.wait_for(got.wait(), 5)
            self.assertEqual(received[0], xgate.NO_OPERATION)
            self.assertEqual(bytes(received[len(FAKE_INPUT) :]), GET_IMAGE)
            writer.close()
            gate.cancel()
        server.close()


if __name__ == "__main__":
    unittest.main(verbosity=2)

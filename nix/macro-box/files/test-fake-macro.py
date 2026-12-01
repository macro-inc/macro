#!/usr/bin/env python3
"""A stand-in Macro backend on 127.0.0.1:<port>, for the boot-path VM test
and the boot timings on an Incus host (nix/macro-box/AGENTS.md).

Answers the pairing claim with a credential and accepts macrod's runtime
websocket, holding it open; everything else is 404. With a second argument,
a file holding a JSON object, it sends macrod one ApplyAgent with that
object as the agent's environment once the websocket opens, as the service
does for an agent teammate's computer. Logs one line per claim, connection
and message, prefixed with seconds since boot."""
import base64
import hashlib
import json
import socketserver
import sys
import time
from http.server import BaseHTTPRequestHandler

PORT = int(sys.argv[1]) if len(sys.argv) > 1 else 41009
APPLY_AGENT = sys.argv[2] if len(sys.argv) > 2 else None
HARNESS = {
    "id": "00000000-0000-0000-0000-0000000000a1",
    "kind": "macrod",
    "name": "probe",
    "owner": {"type": "user", "user_id": "macro|probe@example.com"},
    "created_by": "macro|probe@example.com",
    "created_at": "2026-11-17T00:00:00Z",
    "updated_at": "2026-11-17T00:00:00Z",
    "connected": False,
    "last_connected_at": None,
}


def log(message):
    print(f"{time.clock_gettime(time.CLOCK_BOOTTIME):.3f} {message}", file=sys.stderr, flush=True)


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *args):
        pass

    def do_POST(self):
        length = int(self.headers.get("content-length") or 0)
        self.rfile.read(length)
        if self.path.endswith("/claim"):
            log(f"claim {self.path}")
            body = json.dumps({"harness": HARNESS, "token": "mhns_probe"}).encode()
            self.send_response(200)
            self.send_header("content-type", "application/json")
            self.send_header("content-length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        self.not_found()

    def do_GET(self):
        if self.path.endswith("/runtime/ws") and self.headers.get("upgrade", "").lower() == "websocket":
            log(f"runtime ws {self.path}")
            key = self.headers["sec-websocket-key"]
            accept = base64.b64encode(
                hashlib.sha1((key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode()).digest()
            ).decode()
            self.send_response(101)
            self.send_header("upgrade", "websocket")
            self.send_header("connection", "Upgrade")
            self.send_header("sec-websocket-accept", accept)
            self.end_headers()
            self.wfile.flush()
            if APPLY_AGENT:
                with open(APPLY_AGENT) as file:
                    environment = json.load(file)
                self.send_text(json.dumps({"type": "applyAgent", "environment": environment}))
                log("sent applyAgent")
            # Hold the connection: answer macrod's pings, so it doesn't take
            # a quiet socket for a dead one and redial (each redial would be
            # sent ApplyAgent again), and discard everything else.
            while (frame := self.read_frame()) is not None:
                opcode, payload = frame
                if opcode == 0x9:
                    self.send_frame(0xA, payload)
                elif opcode == 0x8:
                    break
            self.close_connection = True
            return
        self.not_found()

    def send_text(self, text):
        """One unmasked websocket text frame, as a server sends it."""
        self.send_frame(0x1, text.encode())

    def send_frame(self, opcode, payload):
        """One unmasked, final websocket frame."""
        if len(payload) < 126:
            header = bytes([0x80 | opcode, len(payload)])
        else:
            header = bytes([0x80 | opcode, 126]) + len(payload).to_bytes(2, "big")
        self.wfile.write(header + payload)
        self.wfile.flush()

    def read_exactly(self, count):
        data = b""
        while len(data) < count:
            chunk = self.rfile.read(count - len(data))
            if not chunk:
                return None
            data += chunk
        return data

    def read_frame(self):
        """The next frame macrod sends (masked, as a client's are), or None once it closes."""
        head = self.read_exactly(2)
        if head is None:
            return None
        opcode = head[0] & 0x0F
        length = head[1] & 0x7F
        if length == 126:
            extended = self.read_exactly(2)
            if extended is None:
                return None
            length = int.from_bytes(extended, "big")
        elif length == 127:
            extended = self.read_exactly(8)
            if extended is None:
                return None
            length = int.from_bytes(extended, "big")
        mask = self.read_exactly(4) if head[1] & 0x80 else b"\0\0\0\0"
        payload = self.read_exactly(length) if length else b""
        if mask is None or payload is None:
            return None
        return opcode, bytes(byte ^ mask[index % 4] for index, byte in enumerate(payload))

    def not_found(self):
        self.send_response(404)
        self.send_header("content-length", "0")
        self.end_headers()


class Server(socketserver.ThreadingMixIn, socketserver.TCPServer):
    allow_reuse_address = True
    daemon_threads = True


log("listening")
Server(("127.0.0.1", PORT), Handler).serve_forever()

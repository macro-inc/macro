# Stand-ins for the VM test's browser network, one role per process:
#
# - `macro <port>`: Macro's auth service and any site. GET
#   /team_agents/me/browser_network with the agent's key answers
#   /run/test-browser-network.json (direct when absent; 409 while
#   /run/test-browser-network-refuse exists); any other path is a
#   page that prints the browser's time zone and language.
# - `pool <port>`: a residential pool. HTTP CONNECT with Basic auth
#   pool-user:pool-pass; it logs each tunnel's target and each refusal.
import base64
import os
import select
import socket
import sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

SETTING = "/run/test-browser-network.json"
# While it exists, the setting is refused (a 409, as for a removed pool).
REFUSE = "/run/test-browser-network-refuse"
PAGE = b"""<!doctype html><title>where</title><body><script>
document.body.innerText = 'where: ' + Intl.DateTimeFormat().resolvedOptions().timeZone + ' ' + navigator.language;
</script></body>"""


class Macro(BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path == "/team_agents/me/browser_network":
            if self.headers.get("x-macro-user-api-key") != "mak_test":
                self.send_response(401)
                self.end_headers()
                return
            if os.path.exists(REFUSE):
                print("browser network refused", flush=True)
                self.send_response(409)
                self.end_headers()
                return
            body = open(SETTING, "rb").read() if os.path.exists(SETTING) else b'{"kind":"direct"}'
            print("browser network read", flush=True)
            self.send_response(200)
            self.send_header("content-type", "application/json")
        else:
            print(f"page {self.headers.get('host')}{self.path}", flush=True)
            body = PAGE
            self.send_response(200)
            self.send_header("content-type", "text/html")
        self.send_header("content-length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


class Pool(BaseHTTPRequestHandler):
    def do_CONNECT(self):
        expected = "Basic " + base64.b64encode(b"pool-user:pool-pass").decode()
        if self.headers.get("proxy-authorization") != expected:
            print(f"refused {self.path}", flush=True)
            self.send_response(407)
            self.send_header("proxy-authenticate", 'Basic realm="pool"')
            self.end_headers()
            return
        host, port = self.path.rsplit(":", 1)
        try:
            upstream = socket.create_connection((host, int(port)), timeout=5)
        except OSError:
            print(f"unreachable {self.path}", flush=True)
            self.send_response(502)
            self.end_headers()
            return
        print(f"tunnel {self.path}", flush=True)
        self.send_response(200)
        self.end_headers()
        sockets = [self.connection, upstream]
        while True:
            readable, _, _ = select.select(sockets, [], [], 30)
            if not readable:
                break
            for source in readable:
                data = source.recv(65536)
                if not data:
                    upstream.close()
                    return
                (upstream if source is self.connection else self.connection).sendall(data)


role, port = sys.argv[1], int(sys.argv[2])
handler = {"macro": Macro, "pool": Pool}[role]
ThreadingHTTPServer(("127.0.0.1", port), handler).serve_forever()

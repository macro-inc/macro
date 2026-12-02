# Stand-ins for the VM test's browser network, one role per process:
#
# - `macro <port>`: Macro's agent harness service and any site. With the
#   agent's key: GET /team_agents/me/browser_network answers
#   /run/test-browser-network.json (direct, no residential IP, when
#   absent); POST .../renew (`{proxyId, generation, fallback}`) answers the
#   lease in /run/test-browser-network-renew (`kept` when absent; `changed`
#   is answered once, then the file goes), logged as `renew <proxy>
#   <generation> fallback=<fallback>: <lease>`; POST .../failed
#   (`{proxyId, generation, reason}`) answers 202, logged as `failed
#   <proxy> <generation> <reason>`. A body without a proxy and integer
#   generation (or null and null for a renewal), or with an unknown
#   fallback or reason, is a 400. While /run/test-browser-network-down
#   exists, all three answer 503. Other paths on harness.test are 404s
#   (the agent's own harness calls); anywhere else, a page that prints the
#   browser's time zone and language.
# - `pool <port>`: a residential proxy. HTTP CONNECT with Basic auth
#   pool-user:pool-pass; it logs each tunnel's target and each refusal,
#   with its own port.
import base64
import json
import os
import select
import socket
import sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

SETTING = "/run/test-browser-network.json"
RENEW = "/run/test-browser-network-renew"
# While it exists, the browser network's endpoints answer 503.
DOWN = "/run/test-browser-network-down"
BASE = "/team_agents/me/browser_network"
FALLBACKS = {None, "unreachable", "probeFailed", "forwarderExited"}
REASONS = {"probeFailed", "forwarderExited"}
PAGE = b"""<!doctype html><title>where</title><body><script>
document.body.innerText = 'where: ' + Intl.DateTimeFormat().resolvedOptions().timeZone + ' ' + navigator.language;
</script></body>"""


class Macro(BaseHTTPRequestHandler):
    def answer(self, status, body=b"", content_type="application/json"):
        self.send_response(status)
        self.send_header("content-type", content_type)
        self.send_header("content-length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def authorized(self):
        if self.headers.get("x-macro-user-api-key") == "mak_test":
            return True
        self.answer(401)
        return False

    def harness(self):
        return (self.headers.get("host") or "").startswith("harness.test")

    def do_GET(self):
        if self.path != BASE and self.harness():
            self.answer(404)
            return
        if self.path != BASE:
            print(f"page {self.headers.get('host')}{self.path}", flush=True)
            self.answer(200, PAGE, "text/html")
            return
        if not self.authorized():
            return
        if os.path.exists(DOWN):
            print("browser network down", flush=True)
            self.answer(503)
            return
        if os.path.exists(SETTING):
            body = open(SETTING, "rb").read()
        else:
            body = b'{"mode":"direct","reason":"noResidentialIp"}'
        print("browser network read", flush=True)
        self.answer(200, body)

    def do_POST(self):
        if not self.path.startswith(BASE):
            self.answer(404)
            return
        if not self.authorized():
            return
        if os.path.exists(DOWN):
            print("browser network down", flush=True)
            self.answer(503)
            return
        length = int(self.headers.get("content-length", "0"))
        body = json.loads(self.rfile.read(length))
        proxy, generation = body.get("proxyId"), body.get("generation")
        leased = isinstance(proxy, str) and type(generation) is int
        direct = proxy is None and generation is None and "generation" in body
        renewal = self.path == f"{BASE}/renew"
        if renewal:
            valid = (leased or direct) and "fallback" in body and body["fallback"] in FALLBACKS
        else:
            valid = leased and body.get("reason") in REASONS
        if not valid:
            print(f"rejected {self.path} {body}", flush=True)
            self.answer(400)
            return
        if self.path == f"{BASE}/renew":
            lease = open(RENEW).read().strip() if os.path.exists(RENEW) else "kept"
            if lease == "changed":
                os.remove(RENEW)
            print(f"renew {proxy} {generation} fallback={body['fallback']}: {lease}", flush=True)
            self.answer(200, json.dumps({"lease": lease}).encode())
        elif self.path == f"{BASE}/failed":
            print(f"failed {proxy} {generation} {body['reason']}", flush=True)
            self.answer(202)
        else:
            self.answer(404)


class Pool(BaseHTTPRequestHandler):
    def do_CONNECT(self):
        port = self.server.server_address[1]
        expected = "Basic " + base64.b64encode(b"pool-user:pool-pass").decode()
        if self.headers.get("proxy-authorization") != expected:
            print(f"pool {port} refused {self.path}", flush=True)
            self.send_response(407)
            self.send_header("proxy-authenticate", 'Basic realm="pool"')
            self.end_headers()
            return
        host, target = self.path.rsplit(":", 1)
        try:
            upstream = socket.create_connection((host, int(target)), timeout=5)
        except OSError:
            print(f"pool {port} unreachable {self.path}", flush=True)
            self.send_response(502)
            self.end_headers()
            return
        print(f"pool {port} tunnel {self.path}", flush=True)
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

# Stand-ins for the VM test's browser network, one role per process:
#
# - `macro <port>`: Macro's agent harness service and any site. With the
#   computer's browser network key (any other credential, the agent's own
#   Macro key among them, is a 403, logged as `refused key`), against the
#   setting in /run/test-browser-network.json
#   (direct, no residential IP, when absent):
#   - GET /team_agents/me/browser_network answers the setting. A
#     `validUntilEpoch` in it (the stand-in's own field) becomes
#     `validForSeconds`, what is left of it.
#   - POST .../renew (`{proxyId, generation, fallback}`, `fallback` null or
#     `{reason, id, proxyId, generation}`) answers from the lease it names:
#     `kept` for the setting's proxy and generation (with
#     `validForSeconds` as above), `changed` for any other while the
#     setting is residential, `none` for a lease while it is direct, and
#     `kept` for no lease while direct. Logged as `renew <proxy>
#     <generation> fallback=None: <lease>` or `renew <proxy> <generation>
#     fallback=<reason> id=<id> from=<proxy> <generation>: <lease>`.
#   - POST .../failed (`{proxyId, generation, reason, fallbackId}`) answers
#     202, logged as `failed <proxy> <generation> <reason> fallback=<id>`.
#   A body that doesn't have those shapes is a 400. While
#   /run/test-browser-network-down exists, all three answer 503; while
#   /run/test-browser-network-get-down exists, only the GET does, and while
#   /run/test-browser-network-failed-down exists, only .../failed (logged
#   as `failed down`). Other paths on harness.test are 404s (the agent's
#   own harness calls); anywhere else, a page that prints the browser's
#   time zone and language.
# - `pool <port>`: a residential proxy. HTTP CONNECT with Basic auth
#   pool-user:pool-pass; it logs each tunnel's target and each refusal,
#   with its own port.
import base64
import json
import os
import select
import socket
import sys
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

SETTING = "/run/test-browser-network.json"
# While it exists, the browser network's endpoints answer 503.
DOWN = "/run/test-browser-network-down"
GET_DOWN = "/run/test-browser-network-get-down"
FAILED_DOWN = "/run/test-browser-network-failed-down"
BASE = "/team_agents/me/browser_network"
# The harness's egress route the forwarder reports its bytes to, logged as
# `usage <session> <total bytes>`.
USAGE = "/egress/brain/proxy/usage"
FALLBACKS = {"unreachable", "probeFailed", "forwarderExited"}
REASONS = {"probeFailed", "forwarderExited"}


def setting():
    if os.path.exists(SETTING):
        return json.load(open(SETTING))
    return {"mode": "direct", "reason": "noResidentialIp"}


def with_validity(answer, current):
    if "validUntilEpoch" in current:
        answer["validForSeconds"] = max(0, int(current["validUntilEpoch"] - time.time()))
    return answer


def lease_shape(body):
    proxy, generation = body.get("proxyId"), body.get("generation")
    if isinstance(proxy, str) and type(generation) is int:
        return True
    return proxy is None and generation is None and "proxyId" in body and "generation" in body


def fallback_shape(fallback):
    return fallback is None or (
        isinstance(fallback, dict)
        and fallback.get("reason") in FALLBACKS
        and isinstance(fallback.get("id"), str)
        and lease_shape(fallback)
    )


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
        if self.headers.get("x-macro-browser-network-key") == "mbn_test":
            return True
        print("refused key", flush=True)
        self.answer(403)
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
        if os.path.exists(DOWN) or os.path.exists(GET_DOWN):
            print("browser network down", flush=True)
            self.answer(503)
            return
        current = setting()
        answer = {k: v for k, v in current.items() if k != "validUntilEpoch"}
        print("browser network read", flush=True)
        self.answer(200, json.dumps(with_validity(answer, current)).encode())

    def do_POST(self):
        if self.path == USAGE:
            # The forwarder's byte count, with the agent's brain key.
            if self.headers.get("authorization") != "Bearer mak_test":
                self.answer(403)
                return
            length = int(self.headers.get("content-length", "0"))
            body = json.loads(self.rfile.read(length))
            print(f"usage {body.get('sessionId')} {body.get('totalBytes')}", flush=True)
            self.answer(204)
            return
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
        if self.path == f"{BASE}/renew":
            fallback = body.get("fallback", "missing")
            if not (lease_shape(body) and fallback_shape(fallback)):
                print(f"rejected {self.path} {body}", flush=True)
                self.answer(400)
                return
            current = setting()
            if current.get("mode") == "residential":
                ours = proxy == current["proxyId"] and generation == current["generation"]
                lease = "kept" if ours else "changed"
            else:
                lease = "none" if proxy is not None else "kept"
            if fallback is None:
                told = "fallback=None"
            else:
                told = (
                    f"fallback={fallback['reason']} id={fallback['id']}"
                    f" from={fallback['proxyId']} {fallback['generation']}"
                )
            print(f"renew {proxy} {generation} {told}: {lease}", flush=True)
            answer = {"lease": lease}
            if lease == "kept" and proxy is not None:
                answer = with_validity(answer, current)
            self.answer(200, json.dumps(answer).encode())
        elif self.path == f"{BASE}/failed":
            if not (
                isinstance(proxy, str)
                and type(generation) is int
                and body.get("reason") in REASONS
                and isinstance(body.get("fallbackId"), str)
            ):
                print(f"rejected {self.path} {body}", flush=True)
                self.answer(400)
                return
            if os.path.exists(FAILED_DOWN):
                print("failed down", flush=True)
                self.answer(503)
                return
            print(f"failed {proxy} {generation} {body['reason']} fallback={body['fallbackId']}", flush=True)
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

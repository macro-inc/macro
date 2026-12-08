# Stand-ins for the VM tests' browser network, one role per process:
#
# - `site <port>`: any site, Macro's gateway among them: a page that prints
#   the browser's time zone and language, logged as `page <host><path>`.
# - `pool <port>`: a residential proxy. HTTP CONNECT with Basic auth
#   pool-user:pool-pass; it logs each tunnel's target and each refusal,
#   with its own port.
import base64
import select
import socket
import sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PAGE = b"""<!doctype html><title>where</title><body><script>
document.body.innerText = 'where: ' + Intl.DateTimeFormat().resolvedOptions().timeZone + ' ' + navigator.language;
</script></body>"""


class Site(BaseHTTPRequestHandler):
    def do_GET(self):
        print(f"page {self.headers.get('host')}{self.path}", flush=True)
        self.send_response(200)
        self.send_header("content-type", "text/html")
        self.send_header("content-length", str(len(PAGE)))
        self.end_headers()
        self.wfile.write(PAGE)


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
handler = {"site": Site, "pool": Pool}[role]
ThreadingHTTPServer(("127.0.0.1", port), handler).serve_forever()

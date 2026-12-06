# Raw RFB frames (BGR0) from the Connect browser's x11vnc, for record.sh. Args: <fps>.
import socket, struct, sys, time
fps = float(sys.argv[1]); s = socket.create_connection(('127.0.0.1', 5901)); s.settimeout(30)
def rd(n):
    b = bytearray(n); v = memoryview(b); i = 0
    while i < n:
        r = s.recv_into(v[i:]); 
        if not r: raise EOFError
        i += r
    return bytes(b)
ver = rd(12); s.sendall(b'RFB 003.008\n')
n = rd(1)[0]; types = rd(n)
assert 1 in types, types
s.sendall(b'\x01')
assert struct.unpack('>I', rd(4))[0] == 0
s.sendall(b'\x01')
w, h = struct.unpack('>HH', rd(4)); rd(16); rd(struct.unpack('>I', rd(4))[0])
print(w, h, file=sys.stderr, flush=True)
# 32bpp little-endian BGRX, raw encoding only.
s.sendall(b'\x00\0\0\0' + struct.pack('>BBBBHHHBBB3x', 32, 24, 0, 1, 255, 255, 255, 16, 8, 0))
s.sendall(b'\x02\0' + struct.pack('>Hi', 1, 0))
fb = bytearray(w * h * 4); out = sys.stdout.buffer
s.sendall(b'\x03\0' + struct.pack('>HHHH', 0, 0, w, h))
next_t = time.time(); pending = True
s.settimeout(0.05)
buf_ok = True
while True:
    now = time.time()
    if now >= next_t:
        out.write(fb); out.flush(); next_t += 1 / fps
        if not pending:
            s.sendall(b'\x03\x01' + struct.pack('>HHHH', 0, 0, w, h)); pending = True
    try:
        t = s.recv(1, socket.MSG_PEEK)
    except (socket.timeout, TimeoutError):
        continue
    s.settimeout(30)
    t = rd(1)[0]
    if t == 0:
        rd(1); n = struct.unpack('>H', rd(2))[0]
        for _ in range(n):
            x, y, rw, rh, enc = struct.unpack('>HHHHi', rd(12))
            assert enc == 0, enc
            data = rd(rw * rh * 4)
            for row in range(rh):
                o = (y + row) * w * 4 + x * 4
                fb[o:o + rw * 4] = data[row * rw * 4:(row + 1) * rw * 4]
        pending = False
    elif t == 1:
        rd(3); n = struct.unpack('>H', rd(2))[0]; rd(6 * n)
    elif t == 2:
        pass
    elif t == 3:
        rd(3); rd(struct.unpack('>I', rd(4))[0])
    s.settimeout(0.05)

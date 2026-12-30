#!/usr/bin/env python3
"""Bridge a browser WebSocket to the simulator cable. Standard library only.

  cargo sim -- --term-headless 600 --term-tcp 7341
  python3 tools/lookout_bridge.py 8765 7341

The live page opens ws://127.0.0.1:8765 when Connect simulator is pressed.
"""
import base64
import hashlib
import socket
import sys
import threading

GUID = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"


def accept(key):
    digest = hashlib.sha1((key + GUID).encode()).digest()
    return base64.b64encode(digest).decode()


def read_frame(conn):
    hdr = conn.recv(2)
    if len(hdr) < 2:
        return None
    opcode = hdr[0] & 0x0F
    masked = hdr[1] & 0x80
    n = hdr[1] & 0x7F
    if n == 126:
        n = int.from_bytes(conn.recv(2), "big")
    elif n == 127:
        n = int.from_bytes(conn.recv(8), "big")
    mask = conn.recv(4) if masked else b"\0\0\0\0"
    data = bytearray()
    while len(data) < n:
        chunk = conn.recv(n - len(data))
        if not chunk:
            return None
        data.extend(chunk)
    if masked:
        data = bytes(b ^ mask[i % 4] for i, b in enumerate(data))
    if opcode == 8:
        return None
    return bytes(data)


def send_frame(conn, data):
    n = len(data)
    if n < 126:
        hdr = bytes([0x82, n])
    else:
        hdr = bytes([0x82, 126]) + n.to_bytes(2, "big")
    conn.sendall(hdr + data)


# The simulator cable takes one client. A new browser session replaces the last one.
current = {"conn": None, "radio": None}
current_lock = threading.Lock()


def pipe(conn, host, port):
    radio = socket.create_connection((host, port))
    radio.settimeout(0.2)
    with current_lock:
        old_conn, old_radio = current["conn"], current["radio"]
        current["conn"], current["radio"] = conn, radio
    for old in (old_conn, old_radio):
        if old is not None and old is not conn and old is not radio:
            try:
                old.close()
            except OSError:
                pass
    stop = threading.Event()

    def down():
        while not stop.is_set():
            try:
                data = radio.recv(4096)
            except socket.timeout:
                continue
            except OSError:
                break
            if not data:
                break
            try:
                send_frame(conn, data)
            except OSError:
                break
        stop.set()

    threading.Thread(target=down, daemon=True).start()
    while not stop.is_set():
        try:
            data = read_frame(conn)
        except OSError:
            break
        if data is None:
            break
        if data:
            radio.sendall(data)
    stop.set()
    radio.close()
    conn.close()
    with current_lock:
        if current["conn"] is conn:
            current["conn"] = None
            current["radio"] = None


def main():
    ws_port = int(sys.argv[1]) if len(sys.argv) > 1 else 8765
    tcp_port = int(sys.argv[2]) if len(sys.argv) > 2 else 7341
    srv = socket.socket()
    srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    srv.bind(("127.0.0.1", ws_port))
    srv.listen(4)
    print(f"lookout bridge ws://127.0.0.1:{ws_port} -> 127.0.0.1:{tcp_port}", flush=True)
    while True:
        conn, _ = srv.accept()
        req = b""
        while b"\r\n\r\n" not in req:
            chunk = conn.recv(1024)
            if not chunk:
                break
            req += chunk
        key = ""
        for line in req.decode("latin1").split("\r\n"):
            if line.lower().startswith("sec-websocket-key:"):
                key = line.split(":", 1)[1].strip()
        if not key:
            conn.close()
            continue
        conn.sendall(
            (
                "HTTP/1.1 101 Switching Protocols\r\n"
                "Upgrade: websocket\r\n"
                "Connection: Upgrade\r\n"
                f"Sec-WebSocket-Accept: {accept(key)}\r\n\r\n"
            ).encode()
        )
        threading.Thread(target=pipe, args=(conn, "127.0.0.1", tcp_port), daemon=True).start()


if __name__ == "__main__":
    main()

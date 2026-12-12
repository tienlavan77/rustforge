"""Host-owned bounded gateway/MCP broker; credentials never enter the sandbox.
Broker gateway/MCP bounded thuộc host; credential không đi vào sandbox.
"""
import concurrent.futures
import http.client
import json
import selectors
import socket
import ssl
import sys
import time
import urllib.parse

MAX_BODY = 2 * 1024 * 1024
MAX_RESPONSE = 16 * 1024 * 1024
MAX_HEADER = 32768


# Read one bounded HTTP request; reject proxy and ambiguous framing.
# Đọc một request HTTP bounded; chặn proxy và framing mơ hồ.
def read_request(peer):
    data = bytearray()
    while b"\r\n\r\n" not in data:
        chunk = peer.recv(1)
        if not chunk or len(data) >= MAX_HEADER:
            raise ValueError("header")
        data.extend(chunk)
    lines = bytes(data[:-4]).split(b"\r\n")
    method, target, version = lines[0].decode("ascii").split(" ")
    if method not in ("GET", "POST") or version != "HTTP/1.1":
        raise ValueError("method")
    if target not in ("/v1/responses", "/v1/models"):
        raise ValueError("route")
    if (method, target) not in (("POST", "/v1/responses"), ("GET", "/v1/models")):
        raise ValueError("method")
    headers = {}
    for line in lines[1:]:
        name, value = line.decode("ascii").split(":", 1)
        name = name.lower()
        if name in headers or len(name) > 128:
            raise ValueError("duplicate")
        headers[name] = value.strip()
    if "transfer-encoding" in headers or "expect" in headers:
        raise ValueError("framing")
    length = int(headers.get("content-length", "0"))
    if length < 0 or length > MAX_BODY:
        raise ValueError("size")
    if method == "GET" and length:
        raise ValueError("body")
    body = bytearray()
    while len(body) < length:
        chunk = peer.recv(min(8192, length - len(body)))
        if not chunk:
            raise ValueError("body")
        body.extend(chunk)
    return method, target, bytes(body)


# Forward only to the pinned HTTPS gateway; never follow redirects or caller headers.
# Chỉ chuyển tới gateway HTTPS cố định; không theo redirect/header caller.
def gateway(peer, config, expires):
    method, path, body = read_request(peer)
    route = urllib.parse.urlsplit(config["gateway"])
    connection = http.client.HTTPSConnection(
        route.hostname, route.port or 443, timeout=30, context=ssl.create_default_context()
    )
    try:
        suffix = path.removeprefix("/v1")
        connection.request(method, route.path.rstrip("/") + suffix, body=body,
                           headers={"Authorization": "Bearer " + config["key"],
                                    "Content-Type": "application/json",
                                    "Accept-Encoding": "identity"})
        response = connection.getresponse()
        if response.status != 200:
            peer.sendall(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            return
        kind = response.getheader("Content-Type", "").split(";")[0]
        if kind not in ("application/json", "text/event-stream"):
            raise ValueError("content_type")
        peer.sendall(("HTTP/1.1 200 OK\r\nContent-Type: " + kind +
                      "\r\nConnection: close\r\n\r\n").encode("ascii"))
        size = 0
        while time.monotonic() < expires:
            chunk = response.read1(8192)
            if not chunk:
                return
            size += len(chunk)
            if size > MAX_RESPONSE:
                raise ValueError("response_size")
            peer.sendall(chunk)
    finally:
        connection.close()


# Relay only one host-selected MCP endpoint with a total byte budget.
# Chỉ relay một endpoint MCP host chọn với quota byte tổng.
def mcp(peer, config, expires):
    if not config.get("mcp"):
        raise ValueError("mcp_disabled")
    with socket.create_connection(("127.0.0.1", config["mcp"]), timeout=5) as remote:
        peer.setblocking(False)
        remote.setblocking(False)
        with selectors.DefaultSelector() as selected:
            selected.register(peer, selectors.EVENT_READ, remote)
            selected.register(remote, selectors.EVENT_READ, peer)
            total = 0
            while time.monotonic() < expires:
                for key, _ in selected.select(1):
                    chunk = key.fileobj.recv(8192)
                    if not chunk:
                        return
                    total += len(chunk)
                    if total > MAX_RESPONSE:
                        raise ValueError("mcp_size")
                    destination = key.data
                    destination.settimeout(10)
                    destination.sendall(chunk)
                    destination.setblocking(False)


# Admit bounded concurrency and suppress all raw diagnostics.
# Giới hạn đồng thời và không xuất chẩn đoán thô.
def handle(peer, config, expires, permits):
    try:
        peer.settimeout(30)
        mode = bytearray()
        while not mode.endswith(b"\n") and len(mode) <= 16:
            byte = peer.recv(1)
            if not byte:
                return
            mode.extend(byte)
        if mode == b"gateway\n":
            gateway(peer, config, expires)
        elif mode == b"mcp\n":
            mcp(peer, config, expires)
    except Exception:
        try:
            peer.sendall(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
        except OSError:
            pass
    finally:
        peer.close()
        permits.release()


# Acquire secret once through stdin, then serve only this run's private socket until expiry.
# Nhận secret một lần qua stdin rồi phục vụ socket riêng của run tới khi hết hạn.
def main():
    import threading
    raw = sys.stdin.buffer.readline(65537)
    if len(raw) > 65536:
        raise ValueError("config")
    config = json.loads(raw)
    route = urllib.parse.urlsplit(config["gateway"])
    if route.scheme != "https" or not route.hostname or route.username or route.query or route.fragment:
        raise ValueError("gateway")
    expires = time.monotonic() + min(config["lifetime"], 600)
    permits = threading.BoundedSemaphore(4)
    with socket.socket(socket.AF_UNIX) as listener:
        listener.bind(config["socket"])
        listener.listen(4)
        listener.settimeout(1)
        print("ready", flush=True)
        with concurrent.futures.ThreadPoolExecutor(max_workers=4) as pool:
            while time.monotonic() < expires:
                try:
                    peer, _ = listener.accept()
                except socket.timeout:
                    continue
                if not permits.acquire(False):
                    peer.close()
                    continue
                pool.submit(handle, peer, config, expires, permits)


if __name__ == "__main__":
    try:
        main()
    except Exception:
        sys.exit(1)

"""Exercise rotating CLI refresh with private disposable credentials and loopback HTTP.
Kiểm tra refresh CLI xoay token với credential disposable và HTTP loopback.
"""
import base64
from concurrent.futures import ThreadPoolExecutor
import http.server
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import threading
import time


def token(exp, serial):
    """Create synthetic untrusted JWT metadata. / Tạo metadata JWT fixture chưa xác minh."""
    def encode(value):
        return base64.urlsafe_b64encode(json.dumps(value).encode()).decode().rstrip("=")
    return encode({"alg": "HS256"}) + "." + encode({"exp": exp, "serial": serial}) + ".c2ln"


class Handler(http.server.BaseHTTPRequestHandler):
    """Serve deterministic auth and session endpoints. / Phục vụ endpoint auth/session xác định."""
    def log_message(self, *_):
        """Suppress credential output. / Không xuất credential."""
        pass

    def reply(self, status, body):
        """Write one bounded fixture response. / Ghi response fixture bounded."""
        self.send_response(status)
        self.end_headers()
        self.wfile.write(json.dumps(body).encode())

    def do_POST(self):
        """Rotate only once per supplied refresh token. / Chỉ rotate một lần cho refresh token."""
        assert self.path == "/api/auth/refresh", self.path
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        with self.server.gate:
            if self.server.mode == "offline":
                self.reply(503, {})
                return
            if self.server.mode == "revoked" or body != {"refresh_token": self.server.refresh}:
                self.reply(401, {})
                return
            self.server.rotations += 1
            self.server.access = token(int(time.time()) + 3600, self.server.rotations)
            self.server.refresh = "refresh-" + str(self.server.rotations)
            self.reply(200, {"access_token": self.server.access,
                             "refresh_token": self.server.refresh,
                             "expires_in": 3600, "refresh_expires_in": 604800})

    def do_GET(self):
        """Reject stale access tokens and serve empty session lists. / Từ chối access cũ, trả session rỗng."""
        if self.server.mode == "unauthorized" or self.headers.get("Authorization") != "Bearer " + self.server.access:
            self.reply(401, {})
            return
        self.reply(200, [])


def main():
    """Verify proactive, concurrent, restarted, 401 and unavailable flows without real DB.
    Kiểm tra refresh chủ động/đồng thời/restart/401/lỗi server, không DB thật.
    """
    root = Path(__file__).resolve().parents[2] / ".forgerust/tmp"
    root.mkdir(parents=True, exist_ok=True)
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    server.gate = threading.Lock()
    server.mode = "ok"
    server.rotations = 0
    server.access = token(int(time.time()) + 3600, "initial")
    server.refresh = "refresh-initial"
    threading.Thread(target=server.serve_forever, daemon=True).start()
    try:
        with tempfile.TemporaryDirectory(prefix="auth-refresh-", dir=root) as home:
            base = f"http://127.0.0.1:{server.server_port}"
            env = {"HOME": home, "PATH": os.environ.get("PATH", ""), "FORGERUST_SERVER_URL": base}
            cache = Path(home) / ".config/forgerust/auth.json"
            cache.parent.mkdir(parents=True, mode=0o700)

            def save(access):
                """Save fixture credentials privately. / Lưu credential fixture riêng tư."""
                cache.write_text(json.dumps({"server": base + "/api/auth/login", "token": access,
                                             "refresh_token": server.refresh}))
                cache.chmod(0o600)

            def run():
                """Run a fresh CLI process without interactive input. / Chạy CLI mới không tương tác."""
                return subprocess.run([sys.argv[1], "chat", "--project-id", "10", "session", "list"],
                                      env=env, capture_output=True, text=True, timeout=45)

            save(token(int(time.time()) + 10, "expiring"))
            with ThreadPoolExecutor(max_workers=2) as pool:
                results = list(pool.map(lambda _: run(), range(2)))
            assert all(r.returncode == 0 for r in results), [r.stderr for r in results]
            assert server.rotations == 1, server.rotations
            saved = json.loads(cache.read_text())
            assert saved["token"] == server.access and saved["refresh_token"] == server.refresh
            assert cache.stat().st_mode & 0o777 == 0o600
            assert run().returncode == 0 and server.rotations == 1  # restart reuse

            # Non-expired but rejected access token: refresh after one 401 and retry.
            save(token(int(time.time()) + 3600, "rejected"))
            result = run()
            assert result.returncode == 0, result.stderr
            assert server.rotations == 2
            # A permanently rejected access token gets only one refresh/retry.
            server.mode = "unauthorized"
            rotations = server.rotations
            result = run()
            assert result.returncode != 0 and server.rotations == rotations + 1
            # Server outage must not erase saved refresh state or start interactive login.
            server.mode = "offline"
            save(token(1, "expired"))
            before = cache.read_bytes()
            result = run()
            assert result.returncode != 0 and cache.read_bytes() == before
            assert "Username:" not in result.stderr
            server.mode = "ok"
            assert run().returncode == 0
            # Revoked refresh requests a new login, preserving the file for diagnosis.
            server.mode = "revoked"
            save(token(1, "expired-again"))
            result = run()
            assert result.returncode != 0 and "interactive terminal required" in result.stderr
            assert cache.exists()
            assert all(server.refresh not in r.stdout + r.stderr for r in results)
    finally:
        server.shutdown()
        server.server_close()
    print("PASS: proactive/concurrent refresh, rotated persistence, restart reuse, 401 retry, outage, revocation")


if __name__ == "__main__":
    main()

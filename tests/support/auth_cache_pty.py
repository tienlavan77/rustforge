"""Verify saved login reuse, expiry, server isolation and logout with synthetic credentials.
Kiểm tra tái dùng đăng nhập, hết hạn, cách ly server và logout bằng credential tổng hợp.
"""
import base64
import fcntl
import http.server
import json
import os
from pathlib import Path
import pty
import select
import subprocess
import sys
import tempfile
import termios
import threading
import time


def token(exp):
    """Build fixture claims without real secrets. / Tạo claim fixture không có secret thật."""
    def encode(value):
        return base64.urlsafe_b64encode(json.dumps(value).encode()).rstrip(b"=").decode()
    return encode({"alg": "HS256", "typ": "JWT"}) + "." + encode({"exp": exp}) + ".c2ln"


TOKEN = token(int(time.time()) + 3600)


class Handler(http.server.BaseHTTPRequestHandler):
    """Serve only login and empty chat sessions. / Chỉ phục vụ login và session chat rỗng."""
    def log_message(self, *_):
        """Silence fixture logs. / Tắt log fixture."""
        pass

    def do_POST(self):
        """Authenticate synthetic login. / Xác thực login tổng hợp."""
        assert self.path == "/api/auth/login"
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        assert body == {"username": "fixture", "password": "fixture-pass"}
        self.server.logins += 1
        self.send_response(200)
        self.end_headers()
        self.wfile.write(json.dumps({"access_token": TOKEN}).encode())

    def do_GET(self):
        """Assert the reused token reaches the server. / Xác nhận token tái dùng tới server."""
        assert self.headers["Authorization"] == "Bearer " + TOKEN
        self.send_response(200)
        self.end_headers()
        self.wfile.write(b"[]")


def main():
    """Run login then fresh CLI processes with a disposable HOME and loopback server.
    Chạy login rồi process CLI mới với HOME disposable và server loopback.
    """
    root = Path(__file__).resolve().parents[2] / ".forgerust/tmp"
    root.mkdir(parents=True, exist_ok=True)
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    server.logins = 0
    threading.Thread(target=server.serve_forever, daemon=True).start()
    with tempfile.TemporaryDirectory(prefix="auth-cache-", dir=root) as home:
        env = {"HOME": home, "PATH": os.environ.get("PATH", ""), "TERM": "xterm",
               "FORGERUST_SERVER_URL": "http://127.0.0.1:" + str(server.server_port)}
        master, slave = pty.openpty()
        child = subprocess.Popen([sys.argv[1], "auth", "login", "--shell", "bash"],
                                 stdin=slave, stderr=slave, stdout=subprocess.PIPE, env=env)
        data = b""
        sent_user = sent_password = False
        deadline = time.monotonic() + 15
        try:
            while child.poll() is None and time.monotonic() < deadline:
                if select.select([master], [], [], .05)[0]:
                    data += os.read(master, 8192)
                    if b"Username: " in data and not sent_user:
                        os.write(master, b"fixture\n")
                        sent_user = True
                    if b"Password: " in data and not sent_password:
                        os.write(master, b"fixture-pass\r")
                        sent_password = True
            child.wait(timeout=5)
            assert child.returncode == 0, data
            assert TOKEN.encode() not in data and b"fixture-pass" not in data
            child.stdout.close()
        finally:
            if child.poll() is None:
                child.kill()
                child.wait()
            os.close(master)
            os.close(slave)
        cache = Path(home) / ".config/forgerust/auth.json"
        assert cache.stat().st_mode & 0o777 == 0o600
        assert cache.parent.stat().st_mode & 0o777 == 0o700
        saved = json.loads(cache.read_text())
        assert saved["token"] == TOKEN
        assert "password" not in saved

        def chat(message, environment=env):
            """Run a new noninteractive chat process. / Chạy process chat mới không tương tác."""
            return subprocess.run([sys.argv[1], "chat", "--project-id", "10"], input=message,
                                  text=True, capture_output=True, env=environment, timeout=10)

        for _ in range(2):
            result = chat("::quit\n")
            assert result.returncode == 0, result.stderr
            assert "Username:" not in result.stderr
        assert server.logins == 1
        saved["token"] = token(1)
        cache.write_text(json.dumps(saved))
        result = chat("::quit\n")
        assert result.returncode != 0 and "interactive terminal required" in result.stderr
        saved["token"] = TOKEN
        cache.write_text(json.dumps(saved))
        other = dict(env, FORGERUST_SERVER_URL="http://127.0.0.1:1")
        result = chat("::quit\n", other)
        assert result.returncode != 0 and "interactive terminal required" in result.stderr
        assert cache.exists()
        result = chat("::logout\n")
        assert result.returncode == 0, result.stderr
        assert not cache.exists()
        result = chat("::quit\n")
        assert result.returncode != 0 and "interactive terminal required" in result.stderr
    server.shutdown()
    print("PASS: login saved 0600; restart reuse; expiry; server isolation; logout")


if __name__ == "__main__":
    main()

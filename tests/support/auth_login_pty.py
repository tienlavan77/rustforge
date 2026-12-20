"""Verify interactive login, masking and parent-shell exports against a loopback HTTP fixture.
Kiểm chứng login tương tác, che password và export shell cha với HTTP fixture loopback.
"""
import fcntl
import http.server
import json
import os
import pty
import select
import signal
import subprocess
import sys
import termios
import threading
import time
import tempfile
import shutil
from pathlib import Path

TOKEN = "fixture.payload.signature"
PASSWORD = "synthetic-päss"


# Own a controlling PTY while stdout remains captured by shell command substitution.
# Sở hữu PTY điều khiển trong khi stdout vẫn được shell capture.
def controlling_terminal():
    os.setsid()
    fcntl.ioctl(0, termios.TIOCSCTTY, 0)


# Serve synthetic login responses only; never use a real database or provider.
# Chỉ phục vụ response login tổng hợp; không dùng DB hoặc provider thật.
class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, *_):
        """Suppress request logging / Tắt log request."""
        pass


    def do_GET(self):
        """Serve session list/history / Phục vụ list/history session."""
        self.send_response(200)
        self.end_headers()
        if "/sessions/" in self.path:
            value = {"session": self.server.session, "turns": self.server.turns}
        else:
            value = [self.server.session] if self.server.session else []
        self.wfile.write(json.dumps(value).encode())

    def do_POST(self):
        """Record bounded fixture credentials and return the selected response.
        Ghi credential fixture bounded và trả response được chọn.
        """
        length = int(self.headers.get("Content-Length", "0"))
        assert length < 8192
        self.server.requests.append((self.path, json.loads(self.rfile.read(length))))
        if self.server.mode == "terminal" and self.path == "/api/admin/chat/sessions":
            self.server.session = {"id":"0123456789ab","project_id":10,"profile_id":1,
                                   "title":None,"status":"open","message_file":".forgerust/messages/session-0123456789ab.jsonl","last_sequence":0}
            self.send_response(201)
            self.end_headers()
            self.wfile.write(json.dumps(self.server.session).encode())
            return
        if self.server.mode == "terminal" and "/messages?" in self.path:
            body = self.server.requests[-1][1]
            assert set(body) == {"content", "request_id"}
            turn = {"schema_version":1,"sequence":len(self.server.turns)+1,"request_id":body["request_id"],
                    "owner":{"content":body["content"],"created_at":"now"},
                    "agent":{"content":"fixture reply","profile_id":1,"provider":"openai","model":"fixture","created_at":"now"},
                    "status":"completed"}
            self.server.turns.append(turn)
            self.server.session["last_sequence"] = len(self.server.turns)
            self.send_response(200)
            self.end_headers()
            self.wfile.write(json.dumps(turn).encode())
            return
        if self.path.endswith("/chat"):
            self.send_response(200)
            self.end_headers()
            self.wfile.write(json.dumps({"message": "fixture reply"}).encode())
            return
        mode = self.server.mode
        status = 401 if mode == "unauthorized" else 302 if mode == "redirect" else 200
        self.send_response(status)
        if mode == "redirect":
            self.send_header("Location", "/credential-leak")
        self.end_headers()
        value = {"access_token": "a.b.$(false)" if mode == "invalid" else TOKEN}
        if mode == "wrapped":
            value = {"data": value}
        self.wfile.write(json.dumps(value).encode())


# Drive one real CLI through eval and assert terminal output contains stars, never secrets.
# Điều khiển CLI thật qua eval và kiểm tra terminal có sao, không có secret.
def run_case(binary, mode):
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    server.mode, server.requests = mode, []
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    master, slave = pty.openpty()
    env = os.environ.copy()
    fixture_tmp = Path(__file__).resolve().parents[2] / ".forgerust/tmp"
    fixture_tmp.mkdir(parents=True, exist_ok=True)
    fixture_home = tempfile.mkdtemp(prefix="auth-login-", dir=fixture_tmp)
    env["HOME"] = fixture_home
    env["FORGERUST_SERVER_URL"] = "http://127.0.0.1:%d" % server.server_port
    env["FORGERUST_ADMIN_TOKEN"] = "previous"
    env["FORGERUST_NATIVE_OPERATOR_TOKEN"] = "previous"
    script = """eval "$("$1" auth login --shell bash)"
if [ "$FORGERUST_ADMIN_TOKEN" = "$2" ] && [ "$FORGERUST_NATIVE_OPERATOR_TOKEN" = "$2" ]; then
    printf 'EXPORTS_OK'
else
    printf 'EXPORTS_WRONG'
fi"""
    expected = TOKEN if mode in ("success", "wrapped") else "previous"
    child = subprocess.Popen(
        ["bash", "-c", script, "auth-test", binary, expected],
        stdin=slave, stderr=slave, stdout=subprocess.PIPE, env=env,
        preexec_fn=controlling_terminal,
    )
    os.close(slave)
    transcript = bytearray()
    sent_user = sent_password = False
    try:
        deadline = time.monotonic() + 15
        while child.poll() is None and time.monotonic() < deadline:
            if select.select([master], [], [], .05)[0]:
                try:
                    chunk = os.read(master, 8192)
                except OSError:
                    break
                transcript.extend(chunk)
                if b"Username: " in transcript and not sent_user:
                    os.write(master, b"fixture-user\n")
                    sent_user = True
                if b"Password: " in transcript and not sent_password:
                    if mode == "cancel":
                        os.write(master, b"\x03")
                    else:
                        # Exercise bracketed paste, Unicode and deletion before submission.
                        # Thử paste có bracket, Unicode và xóa trước khi submit.
                        os.write(master, b"\x1b[200~" + PASSWORD.encode() + b"x\x1b[201~")
                        time.sleep(.05)
                        os.write(master, b"\x7f\r")
                    sent_password = True
        child.wait(timeout=5)
        output = child.stdout.read()
        assert output == b"EXPORTS_OK", "shell exports mismatch: " + mode
        assert TOKEN.encode() not in transcript and PASSWORD.encode() not in transcript
        assert b"synthetic" not in transcript
        if mode == "cancel":
            assert not server.requests
        else:
            assert b"*" * (len(PASSWORD) + 1) in transcript, "mask missing"
            assert len(server.requests) == 1, "unexpected retry/redirect"
            path, data = server.requests[0]
            assert path == "/api/auth/login"
            assert data == {"username": "fixture-user", "password": PASSWORD}
        print(mode + ": PASS")
    finally:
        if child.poll() is None:
            os.killpg(child.pid, signal.SIGKILL)
            child.wait(timeout=5)
        os.close(master)
        server.shutdown()
        server.server_close()
        thread.join(timeout=5)
        shutil.rmtree(fixture_home)


if __name__ == "__main__":
    for case in ("success", "wrapped", "unauthorized", "invalid", "redirect", "cancel"):
        run_case(os.path.abspath(sys.argv[1]), case)
    for fixture in ("auth_cache_pty.py", "chat_composer_pty.py"):
        subprocess.run([sys.executable, str(Path(__file__).with_name(fixture)),
                        os.path.abspath(sys.argv[1])], check=True)

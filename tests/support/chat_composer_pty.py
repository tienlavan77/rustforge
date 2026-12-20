#!/usr/bin/env python3
"""Exercise the real chat composer in a PTY with a local HTTP fixture.
Kiểm tra vùng nhập chat thật qua PTY với HTTP fixture cục bộ.
"""
import fcntl
import http.server
import json
import os
import pty
import select
import signal
import struct
import subprocess
import sys
import termios
import threading
import time

MESSAGES = []
SESSION = {"id": "000000000001", "project_id": 10, "profile_id": 1,
           "status": "open", "title": None, "last_sequence": 0,
           "message_file": ".forgerust/messages/session-000000000001.jsonl"}


class Handler(http.server.BaseHTTPRequestHandler):
    """Serve synthetic session/profile data without any database or provider.
    Trả dữ liệu session/profile tổng hợp không dùng database hoặc provider.
    """

    def log_message(self, *_):
        """Suppress HTTP noise. / Ẩn log HTTP fixture."""
        pass

    def reply(self, body):
        """Return a JSON fixture. / Trả JSON fixture."""
        data = json.dumps(body).encode()
        self.send_response(200)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        """Serve profile, session list and history. / Trả profile, danh sách và lịch sử."""
        path = self.path.split("?")[0]
        if path == "/api/admin/agents/1":
            self.reply({"id": 1, "name": "Fixture Coder"})
        elif path.endswith("/000000000001"):
            self.reply({"session": SESSION, "turns": []})
        else:
            self.reply([SESSION])

    def do_POST(self):
        """Record edited input or acknowledge selection. / Ghi input đã sửa hoặc xác nhận chọn."""
        if "/messages?" not in self.path:
            self.send_response(204)
            self.end_headers()
            return
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        MESSAGES.append(body["content"])
        self.reply({"schema_version": 1, "sequence": len(MESSAGES),
                    "request_id": body["request_id"],
                    "owner": {"content": body["content"], "created_at": "fixture"},
                    "agent": {"content": "fixture reply", "profile_id": 1,
                              "provider": "openai", "model": "fixture", "created_at": "fixture"},
                    "status": "completed"})


def main():
    """Check cursor visibility, layout, resize, editing and terminal restoration.
    Kiểm tra con trỏ, bố cục, resize, chỉnh sửa và khôi phục terminal.
    """
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    master, slave = pty.openpty()
    original = termios.tcgetattr(slave)
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 80, 0, 0))
    child = subprocess.Popen(
        [sys.argv[1], "chat", "--project-id", "10"], stdin=slave, stdout=slave, stderr=slave,
        env={"PATH": os.environ.get("PATH", ""), "TERM": "xterm-256color",
             "FORGERUST_ADMIN_TOKEN": "synthetic-jwt",
             "FORGERUST_SERVER_URL": "http://127.0.0.1:" + str(server.server_port)})
    data = b""

    def wait_for(predicate):
        """Read until an assertion is observable, bounded to ten seconds.
        Đọc đến khi quan sát được điều kiện, giới hạn mười giây.
        """
        nonlocal data
        deadline = time.monotonic() + 10
        while time.monotonic() < deadline:
            if predicate(data):
                return
            if select.select([master], [], [], .1)[0]:
                data += os.read(master, 65536)
        raise AssertionError("PTY expectation timed out: " + repr(data[-1000:]))

    try:
        wait_for(lambda d: b"\x1b[22;1H\x1b[48;5;8m\x1b[2K> " in d)
        wait_for(lambda d: "Nhập tin nhắn…".encode() in d)
        assert b"Fixture Coder" not in data
        wait_for(lambda d: b"\x1b[?25h" in d)
        assert b"\x1b[21;1H" in data and b"\x1b[22;1H" in data and b"\x1b[23;1H" in data
        assert b"\x1b[24;1H\x1b[2K" in data
        assert b"48;5;8m" in data or b"100m" in data
        data = b""
        os.write(master, b"ab\x1b[DX\r")
        wait_for(lambda d: b"fixture reply" in d)
        wait_for(lambda d: b"Fixture Coder> fixture reply" in d)
        assert b"> aXb\r\n\r\nFixture Coder> fixture reply\r\n\r\n" in data
        assert b"Agent>" not in data
        assert MESSAGES == ["aXb"], MESSAGES
        data = b""
        os.write(master, b"draft\x1b[A\x1b[B")
        wait_for(lambda d: b"draft" in d)
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 30, 80, 0, 0))
        os.kill(child.pid, signal.SIGWINCH)
        wait_for(lambda d: b"\x1b[27;1H" in d and b"\x1b[30;1H\x1b[2K" in d)
        os.write(master, b"\x1b[H")
        os.write(master, b"\x1b[3~" * 5)
        os.write(master, b"::quit\r")
        wait_for(lambda _: child.poll() is not None)
        assert child.returncode == 0
        assert termios.tcgetattr(slave) == original, "terminal mode was not restored"
        print("PASS: PTY cursor, three input rows, bottom margin, agent name, editing, resize, cleanup")
    finally:
        if child.poll() is None:
            child.kill()
            child.wait()
        os.close(master)
        os.close(slave)
        server.shutdown()


if __name__ == "__main__":
    main()

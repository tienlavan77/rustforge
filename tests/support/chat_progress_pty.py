#!/usr/bin/env python3
"""Verify real CLI raw-mode progress uses CRLF and starts at column zero.
Kiểm tra tiến độ raw-mode CLI thật dùng CRLF và bắt đầu ở cột không.
"""
import fcntl
import http.server
import json
import os
import pty
import select
import struct
import subprocess
import sys
import termios
import threading
import time

SESSION = {"id": "000000000001", "project_id": 10, "profile_id": 1,
           "status": "open", "message_file": ".forgerust/messages/session-000000000001.jsonl",
           "last_sequence": 0}
STARTED = threading.Event()


class Handler(http.server.BaseHTTPRequestHandler):
    """Synthetic authenticated API fixture; no provider/database.
    Fixture API tổng hợp; không dùng provider/database.
    """

    def log_message(self, *_):
        """Suppress fixture logs. / Ẩn log fixture."""
        pass

    def reply(self, value):
        """Send bounded synthetic JSON. / Gửi JSON tổng hợp bounded."""
        body = json.dumps(value).encode()
        self.send_response(200)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        """Provide history and repeated progress to exercise dedupe.
        Trả history và progress lặp để kiểm tra dedupe.
        """
        path = self.path.split("?")[0]
        if path.endswith("/progress"):
            events = []
            if STARTED.is_set():
                for seq, payload in enumerate([
                    {"type": "tool_call", "tool_call_id": "222222222222",
                     "name": "file_read", "arguments": {"path": "README.md"}},
                    {"type": "tool_result", "tool_call_id": "222222222222",
                     "summary": "README.md · lines 1–12 · 333 bytes", "content": None,
                     "reference": None, "is_error": False}
                ], 1):
                    events.append({"schema_version": 1, "event_id": f"{seq:012x}",
                                   "session_id": SESSION["id"], "session_sequence": seq,
                                   "turn_sequence": 1, "invocation_id": "333333333333",
                                   "created_at": "fixture", "payload": payload})
            self.reply(events)
        elif path.endswith("/agents/1"):
            self.reply({"name": "Fixture"})
        elif path.endswith("/000000000001"):
            self.reply({"session": SESSION, "turns": []})
        else:
            self.reply([SESSION])

    def do_POST(self):
        """Delay completion until progress has been rendered.
        Trì hoãn hoàn tất để tiến độ được render trước.
        """
        if "/messages?" not in self.path:
            self.send_response(204)
            self.end_headers()
            return
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        STARTED.set()
        time.sleep(1.5)
        self.reply({"schema_version": 1, "sequence": 1, "request_id": body["request_id"],
                    "owner": {"content": body["content"], "created_at": "fixture"},
                    "agent": {"content": "fixture final", "profile_id": 1, "provider": "openai",
                              "model": "fixture", "created_at": "fixture"},
                    "status": "completed"})


def main():
    """Assert exact raw-terminal line boundaries in a real PTY.
    Xác minh ranh giới dòng raw-terminal trong PTY thật.
    """
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    master, slave = pty.openpty()
    original = termios.tcgetattr(slave)
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 30, 100, 0, 0))
    child = subprocess.Popen(
        [sys.argv[1], "chat", "--project-id", "10"], stdin=slave, stdout=slave, stderr=slave,
        env={"PATH": os.environ.get("PATH", ""), "TERM": "xterm-256color",
             "FORGERUST_ADMIN_TOKEN": "synthetic-jwt",
             "FORGERUST_SERVER_URL": f"http://127.0.0.1:{server.server_port}"})
    data = b""

    def wait_for(marker):
        """Collect until expected bytes arrive. / Thu đến khi có byte mong đợi."""
        nonlocal data
        deadline = time.monotonic() + 10
        while time.monotonic() < deadline:
            if marker in data:
                return
            if select.select([master], [], [], .1)[0]:
                data += os.read(master, 65536)
        raise AssertionError(repr(data[-1500:]))

    try:
        wait_for("Nhập tin nhắn".encode())
        os.write(master, b"read fixture\r")
        wait_for(b"fixture final")
        expected = "  Đang gọi file_read\r\n\r    README.md\r\n".encode()
        assert expected in data, repr(data[-2000:])
        summary = "  ✓ README.md · lines 1–12 · 333 bytes\r\n\r  \r\n".encode()
        assert summary in data
        assert data.count("Đang gọi file_read".encode()) == 1
        assert data.count(summary) == 1
        assert b"pending\r\n" not in data
        # Wait for composer restoration, then keep draining PTY while the child exits.
        # Chờ composer phục hồi, rồi tiếp tục đọc PTY trong lúc child thoát.
        wait_for("Lượt hoàn tất".encode())
        time.sleep(.15)
        os.write(master, b"::quit\r")
        deadline = time.monotonic() + 10
        while child.poll() is None and time.monotonic() < deadline:
            if select.select([master], [], [], .05)[0]:
                data += os.read(master, 65536)
        child.wait(timeout=1)
        assert child.returncode == 0
        assert termios.tcgetattr(slave) == original
        print("PASS: raw PTY tool/path/result CRLF alignment, dedupe, terminal restoration")
    finally:
        if child.poll() is None:
            child.kill()
            child.wait()
        os.close(master)
        os.close(slave)
        server.shutdown()


if __name__ == "__main__":
    main()

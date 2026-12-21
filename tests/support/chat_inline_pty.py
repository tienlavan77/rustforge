#!/usr/bin/env python3
"""Offline main-screen PTY acceptance with a real terminal emulator and SSE fixture.
Nghiệm thu PTY màn hình chính offline qua emulator terminal thật và SSE fixture.
"""
import codecs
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
from urllib.parse import urlparse
import pyte

SESSION = {"id": "000000000001", "project_id": 10, "profile_id": 1,
           "title": "Fixture session", "status": "open", "last_sequence": 0, "timeline_sequence": 0,
           "message_file": ".forgerust/messages/session-000000000001.jsonl"}


class Fixture(http.server.BaseHTTPRequestHandler):
    """Provide deterministic messages, tool events and cancellation without a provider.
    Cung cấp message, tool event và cancel xác định, không gọi provider.
    """
    messages = []
    started = threading.Event()
    cancel = threading.Event()
    allow_finish = threading.Event()
    mode = "composer"

    def log_message(self, *_):
        """Suppress fixture HTTP chatter. / Ẩn log HTTP fixture."""

    def reply(self, value):
        """Write one JSON response. / Ghi một response JSON."""
        data = json.dumps(value).encode()
        self.send_response(200)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        """Serve current history and a delayed SSE text/tool stream.
        Trả history hiện tại và SSE text/tool có trì hoãn.
        """
        path = urlparse(self.path).path
        if path.endswith("/events/stream"):
            if self.mode == "composer":
                self.send_error(404)
                return
            self.send_response(200)
            self.send_header("Content-Type", "text/event-stream")
            self.send_header("Connection", "close")
            self.end_headers()
            self.started.wait(5)
            payloads = [
                ("text_delta", {"content": "I will inspect the code.\n", "final_segment": False}),
                ("tool_started", {"tool_call_id": "222222222222", "name": "code_search",
                                  "arguments": {"query": "ChatSessionService", "path": "src/modules/"}}),
                ("tool_finished", {"tool_call_id": "222222222222", "summary": "3 matched symbols", "is_error": False}),
                ("tool_started", {"tool_call_id": "444444444444", "name": "file_read", "arguments": {"path": "README.md"}}),
                ("tool_finished", {"tool_call_id": "444444444444", "summary": "README.md · 333 bytes", "is_error": False}),
                ("text_delta", {"content": "STREAM_ALPHA", "final_segment": False}),
                ("text_delta", {"content": "_BETA", "final_segment": False}),
                ("text_delta", {"content": "\n" + "\n".join(f"HISTORY_{i:03}" for i in range(60)) + "\nSTREAM_END", "final_segment": True}),
            ]
            for sequence, (kind, payload) in enumerate(payloads, 1):
                event = {"schema_version": 1, "event_id": f"{sequence:012x}",
                         "session_id": SESSION["id"], "session_sequence": sequence,
                         "turn_sequence": 1, "invocation_id": "333333333333",
                         "created_at": "fixture", "kind": kind, "payload": payload}
                frame = ("data: " + json.dumps(event) + "\n\n").encode()
                try:
                    self.wfile.write(frame)
                    self.wfile.flush()
                    # Duplicate one event to prove renderer input dedupe.
                    if sequence == 3:
                        self.wfile.write(frame)
                        self.wfile.flush()
                except (BrokenPipeError, ConnectionResetError):
                    break
                time.sleep(.25)
            return
        if path.endswith("/progress"):
            self.reply([])
        elif path.endswith("/agents/1"):
            self.reply({"id": 1, "name": "Fixture Coder", "model": "fixture", "effort": "high"})
        elif path.endswith("/" + SESSION["id"]):
            self.reply({"session": SESSION, "turns": []})
        else:
            self.reply([SESSION])

    def do_POST(self):
        """Record exact user input and return final/cancelled turns.
        Ghi input user chính xác và trả turn cuối/đã hủy.
        """
        if "/cancel?" in self.path:
            self.cancel.set()
            self.reply(True)
            return
        if "/messages?" not in self.path:
            self.send_response(204)
            self.end_headers()
            return
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        self.messages.append(body["content"])
        self.started.set()
        if self.mode != "composer":
            self.allow_finish.wait(15)
        result = {"schema_version": 1, "sequence": len(self.messages), "request_id": body["request_id"],
                  "owner": {"content": body["content"], "created_at": "fixture"},
                  "status": "completed", "agent": {"content": "fixture reply" if self.mode == "composer" else "STREAM_END",
                  "profile_id": 1, "provider": "openai", "model": "fixture", "created_at": "fixture"}}
        if self.cancel.is_set():
            result.update(status="failed", error_code="CANCELLED", agent=None)
        self.reply(result)


class Terminal:
    """Run the CLI in an emulated terminal and answer cursor-position queries.
    Chạy CLI trong terminal giả lập và trả lời truy vấn vị trí cursor.
    """
    def __init__(self, binary, port):
        """Start an isolated child without user credentials or persistent HOME.
        Khởi động child biệt lập không dùng credential user hoặc HOME thật.
        """
        import tempfile
        self.home = tempfile.TemporaryDirectory(prefix="forgerust-inline-pty-")
        self.master, self.slave = pty.openpty()
        self.original = termios.tcgetattr(self.slave)
        fcntl.ioctl(self.slave, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 120, 0, 0))
        self.screen = pyte.HistoryScreen(120, 24, history=10000)
        self.stream = pyte.Stream(self.screen)
        self.decoder = codecs.getincrementaldecoder("utf-8")("replace")
        self.raw = b""
        self.pending = b""
        os.write(self.slave, b"SHELL_BEFORE_CHAT\r\n")
        self.child = subprocess.Popen([binary, "chat", "--project-id", "10"], stdin=self.slave,
            stdout=self.slave, stderr=self.slave, env={"PATH": os.environ.get("PATH", ""),
            "HOME": self.home.name, "TERM": "xterm-256color", "FORGERUST_ADMIN_TOKEN": "synthetic-jwt",
            "FORGERUST_SERVER_URL": f"http://127.0.0.1:{port}"})

    def text(self):
        """Read native scrollback and visible screen. / Đọc scrollback native và màn hình."""
        history = ["".join(row[x].data for x in range(self.screen.columns)) for row in self.screen.history.top]
        return "\n".join(history + self.screen.display)

    def pump(self, seconds=.05):
        """Parse real terminal output, replying to CPR before processing later bytes.
        Parse output terminal, trả CPR trước khi xử lý byte tiếp theo.
        """
        if not select.select([self.master], [], [], seconds)[0]:
            return
        chunk = os.read(self.master, 65536)
        self.raw += chunk
        self.pending += chunk
        while b"\x1b[6n" in self.pending:
            before, self.pending = self.pending.split(b"\x1b[6n", 1)
            self.stream.feed(self.decoder.decode(before))
            os.write(self.master, f"\x1b[{self.screen.cursor.y+1};{self.screen.cursor.x+1}R".encode())
        # Preserve incomplete query prefixes across PTY reads.
        hold = next((n for n in (3, 2, 1) if self.pending.endswith(b"\x1b[6n"[:n])), 0)
        ready = self.pending[:-hold] if hold else self.pending
        self.pending = self.pending[-hold:] if hold else b""
        self.stream.feed(self.decoder.decode(ready))

    def wait(self, predicate, label, timeout=12):
        """Wait for an observable screen/server state with a bounded deadline.
        Chờ state màn hình/server quan sát được, có deadline bounded.
        """
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            if predicate():
                return
            self.pump()
        raise AssertionError(label + "\n" + self.text()[-2500:])

    def send(self, value):
        """Send terminal bytes. / Gửi byte terminal."""
        os.write(self.master, value)

    def close(self):
        """Kill only the fixture child on failure and remove its temporary HOME.
        Chỉ kill child fixture khi lỗi và xóa HOME tạm.
        """
        if self.child.poll() is None:
            self.child.kill()
        self.child.wait()
        os.close(self.master)
        os.close(self.slave)
        self.home.cleanup()


def main(mode="composer"):
    """Verify inline editing, SSE/interleaving, scrollback, cancel and terminal cleanup.
    Kiểm tra edit inline, SSE/xen kẽ, scrollback, cancel và cleanup terminal.
    """
    Fixture.mode = mode
    Fixture.messages.clear()
    Fixture.started.clear()
    Fixture.cancel.clear()
    Fixture.allow_finish.clear()
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Fixture)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    term = Terminal(sys.argv[1], server.server_port)
    try:
        term.wait(lambda: "Nhập tin nhắn" in term.text(), "composer missing")
        assert b"\x1b[?1049h" not in term.raw, "alternate screen enabled"
        assert b"\x1b[?1000h" not in term.raw and b"\x1b[?1006h" not in term.raw, "mouse captured"
        assert b"\x1b[?2004h" in term.raw, "bracketed paste not enabled"
        term.wait(lambda: "agent: Fixture Coder - fixture - high | Session: Fixture session - 000000000001" in term.text(), "agent/session metadata missing")
        rules = [i for i, line in enumerate(term.screen.display) if "─" in line]
        assert len(rules) >= 2, "composer rules missing"
        top_rule, bottom_rule = rules[-2], rules[-1]
        assert bottom_rule - top_rule >= 2, "composer body missing"
        metadata_row = next((i for i, line in enumerate(term.screen.display) if "agent:" in line), -1)
        assert metadata_row > bottom_rule and term.screen.display[metadata_row].lstrip().startswith("agent:"), "metadata not below composer or not right aligned"
        assert metadata_row == term.screen.lines - 1, "metadata must occupy the last terminal row\n" + "\n".join(term.screen.display)
        if mode == "composer":
            term.send(b"ab\x1b[DX\r")
            term.wait(lambda: "fixture reply" in term.text(), "reply missing")
            assert Fixture.messages == ["aXb"], Fixture.messages
            assert "> aXb" in term.text(), "user message lost"
            # Paste must remain one draft and not submit until Enter.
            term.send("\x1b[200~chào bạn\ndòng hai\x1b[201~".encode())
            term.wait(lambda: "dòng hai" in term.text(), "multiline paste lost")
            assert len(Fixture.messages) == 1, "paste submitted unexpectedly"
            term.send(b"\r")
            term.wait(lambda: len(Fixture.messages) == 2, "paste did not submit")
            term.wait(lambda: "Nhập tin nhắn" in term.text(), "composer not restored")
            assert Fixture.messages[1] == "chào bạn\ndòng hai", Fixture.messages
            block = "one\ntwo\nthree\nfour\nfive"
            term.send(("\x1b[200~" + block + "\x1b[201~").encode())
            term.wait(lambda: all(line in "\n".join(term.screen.display) for line in ["one", "two", "three", "four", "five"]), "composer did not grow")
            term.send(b"\x03")
            term.wait(lambda: "Nhập tin nhắn" in term.text(), "multiline draft clear failed")
        else:
            term.send(b"inspect code\r")
            term.wait(lambda: "inspect code" in term.text(), "user message disappeared before tool")
            term.wait(lambda: "STREAM_ALPHA" in term.text() or "HISTORY_000" in term.text(), "initial stream/tool missing")
            term.send(b"draft-preserved")
            term.wait(lambda: "HISTORY_059" in term.text(), "long response lost")
            # Active text is already in native scrollback before the turn finishes.
            assert "HISTORY_000" in term.text()
            assert "3 matched symbols" in term.text()
            assert "333 bytes" in term.text()
            if mode in ("cancel", "escape"):
                term.send(b"\x1b" if mode == "escape" else b"\x03")
                term.wait(Fixture.cancel.is_set, "cancel key did not reach server")
            Fixture.allow_finish.set()
            term.wait(lambda: "usage:" in term.text() or "CANCELLED" in term.text(), "turn did not finish")
            term.wait(lambda: "draft-preserved" in term.text(), "background output lost draft")
            assert len(Fixture.messages) == 1, "draft submitted in background"
            assert term.text().count("3 matched symbols") == 1, "duplicate tool result"
            term.send(b"\x03")  # Idle Ctrl+C clears the draft.
            term.wait(lambda: "Nhập tin nhắn" in term.text(), "idle draft clear failed")
        term.send(b"resize-draft")
        term.wait(lambda: "resize-draft" in term.text(), "draft missing before resize")
        term.screen.resize(30, 60)
        fcntl.ioctl(term.slave, termios.TIOCSWINSZ, struct.pack("HHHH", 30, 60, 0, 0))
        os.kill(term.child.pid, signal.SIGWINCH)
        term.wait(lambda: "resize-draft" in term.text(), "draft lost after resize")
        for _ in range(8):
            term.pump()
        term.send(b"\x03")
        term.wait(lambda: "Nhập tin nhắn" in term.text(), "draft not cleared")
        term.send(b"::quit\r")
        term.wait(lambda: term.child.poll() is not None, "quit hung")
        while select.select([term.master], [], [], .05)[0]:
            term.pump(0)
        assert term.child.returncode == 0
        assert termios.tcgetattr(term.slave) == term.original, "terminal modes not restored"
        assert b"\x1b[?2004l" in term.raw
        assert b"\x1b[?1049h" not in term.raw
        assert "Đã thoát" in term.text()
        # Chat cleanup mirrors Codex: transcript and pre-chat shell text are removed from the
        # terminal scrollback, while the final exit line remains visible.
        assert "SHELL_BEFORE_CHAT" not in term.text(), "shell scrollback was not erased"
        assert "HISTORY_000" not in term.text(), "chat scrollback was not erased"
        print(f"PASS: inline {mode}: main screen, input, stream/tool order, scrollback, resize, cleanup")
    finally:
        Fixture.allow_finish.set()
        term.close()
        server.shutdown()


if __name__ == "__main__":
    main(sys.argv[2] if len(sys.argv) > 2 else "composer")

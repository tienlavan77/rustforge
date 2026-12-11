#!/usr/bin/env python3
"""Exercise the synthetic renderer client through a real pseudo-terminal.
Kiểm tra client renderer fixture qua pseudo-terminal thật; không đọc/ghi file project.
"""
import errno
import fcntl
import os
import pty
import select
import signal
import struct
import subprocess
import termios
import time

BINARY = "target/debug/examples/tool_preview"


def collect(fd, duration=0.25):
    """Capture only the known public fixture output for a bounded interval.
    Chỉ capture output fixture công khai đã biết trong khoảng thời gian giới hạn.
    """
    output = b""
    until = time.monotonic() + duration
    while time.monotonic() < until:
        if select.select([fd], [], [], 0.02)[0]:
            try:
                chunk = os.read(fd, 65536)
                if not chunk:
                    break
                output += chunk
            except OSError as error:
                if error.errno == errno.EIO:
                    break
                raise
    return output.decode("utf-8", errors="replace")


def scenario(receiving=False):
    """Send actual key/resize events and always reap the owned fixture child.
    Gửi event phím/resize thật và luôn thu hồi process con fixture do test sở hữu.
    """
    pid, fd = pty.fork()
    if pid == 0:
        os.environ["TERM"] = "xterm-256color"
        os.execv(BINARY, [BINARY] + (["--receiving"] if receiving else []))
    reaped = False
    try:
        fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 120, 0, 0))
        initial = collect(fd, 0.8)
        if receiving:
            assert "Đang nhận nội dung" in initial
            os.write(fd, b"v")
            assert "Fixture line" not in collect(fd)
        else:
            assert "125 dòng" in initial
            os.write(fd, b"v")
            assert "Fixture line 4" in collect(fd)
            os.write(fd, b"\x1b[B\x1b[6~")
            assert "Fixture line 12" in collect(fd)
            os.write(fd, b"\x1b[A\x1b[5~")
            assert "Fixture line 1" in collect(fd)
            fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", 16, 40, 0, 0))
            os.kill(pid, signal.SIGWINCH)
            assert "Fixture line" in collect(fd)
            os.write(fd, b"\x1b")
            assert "125 dòng" in collect(fd)
            os.write(fd, b"\r")
            assert "Fixture line 4" in collect(fd)
            os.write(fd, b"d")
            assert "+new" in collect(fd)
            os.write(fd, b"c")
            assert "no commit performed" in collect(fd)
            os.write(fd, b"s")
            stale = collect(fd)
            assert "stale" in stale and "Fixture line" not in stale
        os.write(fd, b"q")
        deadline = time.monotonic() + 3
        while time.monotonic() < deadline:
            done, status = os.waitpid(pid, os.WNOHANG)
            if done:
                reaped = True
                assert os.waitstatus_to_exitcode(status) == 0
                break
            collect(fd, 0.05)
        assert reaped, "fixture viewer failed to exit"
    finally:
        if not reaped:
            os.kill(pid, signal.SIGKILL)
            os.waitpid(pid, 0)
        os.close(fd)


def main():
    """Verify PTY interaction plus static and machine-channel isolation.
    Kiểm tra tương tác PTY cùng cách ly output tĩnh và kênh machine.
    """
    static = subprocess.run([BINARY], capture_output=True, check=True).stdout
    assert b"\x1b" not in static
    assert b"Fixture line 4" not in static
    assert "125 dòng" in static.decode()
    machine = subprocess.run([BINARY, "--machine"], capture_output=True, check=True)
    assert machine.stdout == b"" and machine.stderr == b""
    scenario()
    scenario(True)
    print("PASS: PTY keys/scroll/resize/diff/confirm/stale/stream/exit; non-TTY/machine isolation")


if __name__ == "__main__":
    main()

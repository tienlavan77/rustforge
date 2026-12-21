"""Offline fixture: start follows logs, external restart and rotation preserve the viewer.
Fixture offline: start xem log; restart từ CLI khác và xoay file giữ trình xem.
"""

import os
from pathlib import Path
import selectors
import signal
import socket
import subprocess
import sys
import tempfile
import time


def await_text(viewer, selector, buffer, marker):
    """Wait for bounded viewer output without reading any production logs.
    Đợi output có giới hạn của viewer, không đọc log production.
    """
    deadline = time.monotonic() + 12
    while marker not in buffer:
        assert time.monotonic() < deadline, (marker, buffer)
        assert viewer.poll() is None, buffer
        for key, _ in selector.select(0.1):
            buffer += os.read(key.fd, 65536).decode(errors="replace")
    return buffer


def main():
    """Run two CLI processes against one disposable loopback server fixture.
    Chạy hai process CLI với một server loopback fixture dùng một lần.
    """
    binary = str(Path(sys.argv[1]).resolve())
    with tempfile.TemporaryDirectory(prefix="forgerust-server-cli-") as root:
        root = Path(root)
        log = root / ".forgerust/log/forgerust-server.log"
        log.parent.mkdir(parents=True)
        pidfile = root / "server.pid"
        with socket.socket() as reserve:
            reserve.bind(("127.0.0.1", 0))
            port = reserve.getsockname()[1]
        fake = root / "server-fixture"
        fake.write_text("""#!/usr/bin/env python3
import os, signal, socket, time
from pathlib import Path
log = Path('.forgerust/log/forgerust-server.log')
def emit(message):
    with log.open('a') as out: out.write(message + '\\n')
def stop(*_):
    emit('STOPPING')
    time.sleep(0.3)
    raise SystemExit(0)
signal.signal(signal.SIGTERM, stop)
time.sleep(float(os.environ.get('FIXTURE_STARTUP_DELAY', '0')))
with socket.socket() as server:
    server.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    server.bind(('127.0.0.1', int(os.environ['FIXTURE_PORT'])))
    server.listen()
    emit('START-' + str(os.getpid()))
    while True:
        conn, _ = server.accept()
        conn.close()
""")
        fake.chmod(0o700)
        env = dict(os.environ, FORGERUST_SERVER_BIN=str(fake),
                   FORGERUST_SERVER_PID_FILE=str(pidfile),
                   FORGERUST_SERVER_URL=f"http://127.0.0.1:{port}",
                   FIXTURE_PORT=str(port))
        viewer = subprocess.Popen([binary, "start"], cwd=root, env=env,
                                  stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        selector = selectors.DefaultSelector()
        selector.register(viewer.stdout, selectors.EVENT_READ)
        try:
            buffer = await_text(viewer, selector, "", "START-")
            old_pid = int(pidfile.read_text().split()[0])
            # Missing PID file: rediscover only the matching listener in this root.
            pidfile.unlink()
            adopted = subprocess.run([binary, "server", "status"], cwd=root, env=env,
                                     capture_output=True, text=True, timeout=10)
            assert adopted.returncode == 0 and str(old_pid) in adopted.stdout, adopted
            assert int(pidfile.read_text().split()[0]) == old_pid
            # Wrong live PID must never be signalled, even while a real server exists.
            pidfile.write_text(str(os.getpid()))
            rejected = subprocess.run([binary, "restart"], cwd=root, env=env,
                                      capture_output=True, text=True, timeout=10)
            assert rejected.returncode != 0 and "refusing" in rejected.stderr, rejected
            os.kill(old_pid, 0)
            pidfile.write_text(f"{old_pid} 0")
            rejected = subprocess.run([binary, "stop"], cwd=root, env=env,
                                      capture_output=True, text=True, timeout=10)
            assert rejected.returncode != 0 and "refusing" in rejected.stderr, rejected
            os.kill(old_pid, 0)
            pidfile.write_text(str(old_pid))  # legacy numeric record remains readable
            log.rename(log.with_suffix(".old"))
            log.write_text("ROTATED\n")
            buffer = await_text(viewer, selector, buffer, "ROTATED")
            # Database/registry initialization may take longer than the old five-second window.
            # Khởi tạo database/registry có thể lâu hơn cửa sổ năm giây cũ.
            delayed_env = dict(env, FIXTURE_STARTUP_DELAY="6")
            started = time.monotonic()
            result = subprocess.run([binary, "restart"], cwd=root, env=delayed_env,
                                    capture_output=True, text=True, timeout=40)
            assert result.returncode == 0, result.stderr
            assert time.monotonic() - started >= 6
            new_pid = int(pidfile.read_text().split()[0])
            assert new_pid != old_pid
            buffer = await_text(viewer, selector, buffer, f"START-{new_pid}")
            viewer.send_signal(signal.SIGINT)
            viewer.wait(timeout=5)
            with socket.create_connection(("127.0.0.1", port), timeout=3):
                pass
            result = subprocess.run([binary, "stop"], cwd=root, env=env,
                                    capture_output=True, text=True, timeout=40)
            assert result.returncode == 0, result.stderr
            assert not pidfile.exists()
            # An unrelated process listening on the configured port is not readiness.
            with socket.socket() as occupied:
                occupied.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
                occupied.bind(("127.0.0.1", port))
                occupied.listen()
                rejected = subprocess.run([binary, "restart"], cwd=root, env=env,
                                          capture_output=True, text=True, timeout=10)
                assert rejected.returncode != 0 and "occupied" in rejected.stderr, rejected
                assert not pidfile.exists()
        finally:
            if viewer.poll() is None:
                viewer.kill()
                viewer.wait()
            if pidfile.exists():
                try:
                    os.kill(int(pidfile.read_text().split()[0]), signal.SIGTERM)
                except ProcessLookupError:
                    pass
            selector.close()
    print("PASS: start/view -> rotation -> external restart -> viewer Ctrl+C -> stop")


if __name__ == "__main__":
    main()

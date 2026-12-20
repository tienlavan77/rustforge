"""Real PTY Ctrl-C acceptance with bounded output and owned process accounting.
Nghiệm thu Ctrl-C PTY thật với output bounded và theo dõi process thuộc run.
"""
import errno
import fcntl
import json
import os
import pty
import select
import signal
import subprocess
import sys
import termios
import time

# Follow only children belonging to this process tree; never sweep by executable name.
# Chỉ theo child thuộc cây process này; không quét theo tên executable.
def descendants(parent):
    found = set()
    pending = [parent]
    while pending:
        current = pending.pop()
        try:
            with open("/proc/%d/task/%d/children" % (current, current)) as source:
                children = [int(value) for value in source.read().split()]
        except (FileNotFoundError, ProcessLookupError):
            continue
        for child in children:
            if child not in found:
                found.add(child)
                pending.append(child)
    return found


# Distinguish executing processes from zombies without claiming host-wide reap.
# Phân biệt process đang thực thi với zombie, không claim reap toàn host.
def executing(pid):
    try:
        with open("/proc/%d/stat" % pid) as source:
            state = source.read().rsplit(")", 1)[1].split()[0]
        return state != "Z"
    except FileNotFoundError:
        return False


# Establish a controlling terminal so byte 0x03 generates SIGINT in the foreground CLI group.
# Tạo controlling terminal để byte 0x03 phát SIGINT tới foreground group CLI.
def controlling_terminal():
    os.setsid()
    fcntl.ioctl(0, termios.TIOCSCTTY, 0)
    os.tcsetpgrp(0, os.getpgrp())


# Run a provider prompt explicitly approved by the operator and retain only bounded evidence.
# Chạy prompt provider operator đã duyệt và chỉ giữ evidence bounded.
def main():
    master, slave = pty.openpty()
    executable = sys.argv[1]
    env = os.environ.copy()
    env["RUST_LOG"] = "forgerust::agent=info"
    child = subprocess.Popen([
        executable, "agent", "run", "--backend", "codex", "--timeout-secs", "120",
        "--prompt", "Write a numbered list of 1000 short programming tips. Start immediately. Do not call any tools."
    ], stdin=slave, stdout=slave, stderr=subprocess.PIPE, env=env,
       preexec_fn=controlling_terminal)
    os.close(slave)
    os.set_blocking(child.stderr.fileno(), False)
    deadline = time.monotonic() + 140
    known = set()
    text = bytearray()
    errors = bytearray()
    interrupted = False
    stdout_eof = False
    try:
        while time.monotonic() < deadline:
            known.update(descendants(child.pid))
            readable, _, _ = select.select([master, child.stderr], [], [], 0.05)
            for descriptor in readable:
                try:
                    chunk = os.read(descriptor if isinstance(descriptor, int) else descriptor.fileno(), 8192)
                except OSError as error:
                    if error.errno == errno.EIO:
                        chunk = b""
                    else:
                        raise
                if descriptor == master:
                    if not chunk:
                        stdout_eof = True
                    text.extend(chunk)
                    if chunk and not interrupted:
                        os.write(master, b"\x03")
                        interrupted = True
                else:
                    errors.extend(chunk)
            if len(text) + len(errors) > 1024 * 1024:
                raise AssertionError("bounded output exceeded")
            if child.poll() is not None and stdout_eof:
                break
        assert child.poll() is not None, "CLI cleanup deadline exceeded"
        child.wait(timeout=5)
        remainder = child.stderr.read() or b""
        errors.extend(remainder)
        end = time.monotonic() + 5
        while any(executing(pid) for pid in known) and time.monotonic() < end:
            time.sleep(.05)
        result = {
            "ctrl_c_sent_via_pty": interrupted,
            "delta_observed": bool(text),
            "cancelled_result": b"ACP session cancelled" in errors,
            "ctrl_c_received": b"ctrl_c_received=true" in errors,
            "cancel_requested": b"cancel_requested=true" in errors,
            "adapter_cancel_acknowledged": b"adapter_cancel_acknowledged=true" in errors,
            "broker_closed": b"broker_closed=true" in errors,
            "scratch_cleaned": b"scratch_cleaned=true" in errors,
            "leader_exited": child.returncode is not None,
            "owned_processes_observed": len(known),
            "owned_processes_still_executing": sum(executing(pid) for pid in known),
            "stdout_closed": stdout_eof,
            "exit_code": child.returncode
        }
        print(json.dumps(result), flush=True)
        assert result["ctrl_c_sent_via_pty"] and result["delta_observed"]
        assert result["cancelled_result"] and result["leader_exited"]
        assert result["ctrl_c_received"] and result["broker_closed"] and result["scratch_cleaned"]
        assert result["owned_processes_observed"] > 0 and result["owned_processes_still_executing"] == 0
        assert result["stdout_closed"]
    finally:
        if child.poll() is None:
            os.killpg(child.pid, signal.SIGKILL)
            child.wait(timeout=5)
        os.close(master)


if __name__ == "__main__":
    main()

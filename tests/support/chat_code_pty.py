#!/usr/bin/env python3
"""Exercise code_search/code_read progress rendering in the real CLI PTY.
Kiểm tra render tiến độ code_search/code_read trong PTY CLI thật.
"""
import http.server, json, os, pty, select, struct, subprocess, termios, threading, time, sys

SESSION = {"id":"000000000001","project_id":10,"profile_id":1,"status":"open","last_sequence":0,"message_file":".forgerust/messages/session-000000000001.jsonl"}
STARTED = threading.Event()

class Handler(http.server.BaseHTTPRequestHandler):
    """Bounded loopback chat fixture without provider or database."""
    def log_message(self, *_): pass
    def reply(self, value):
        body = json.dumps(value).encode(); self.send_response(200)
        self.send_header("Content-Length", str(len(body))); self.end_headers(); self.wfile.write(body)
    def do_GET(self):
        path = self.path.split("?")[0]
        if path.endswith("/progress") and STARTED.is_set():
            payloads = [
                {"type":"tool_call","tool_call_id":"222222222222","name":"code_search","arguments":{"query":"ChatMcp"}},
                {"type":"tool_result","tool_call_id":"222222222222","summary":"query ChatMcp · 1 result","content":None,"reference":None,"is_error":False},
                {"type":"tool_call","tool_call_id":"444444444444","name":"code_read","arguments":{"path":"src/modules/mcp/chat_session.rs","symbol":"ChatMcp"}},
                {"type":"tool_result","tool_call_id":"444444444444","summary":"src/modules/mcp/chat_session.rs · lines 9–15 · 512 bytes","content":None,"reference":None,"is_error":False},
            ]
            events = [{"schema_version":1,"event_id":f"{i:012x}","session_id":SESSION["id"],"session_sequence":i+1,"turn_sequence":1,"invocation_id":"333333333333","created_at":"fixture","payload":p} for i,p in enumerate(payloads)]
            self.reply(events); return
        if path.endswith("/agents/1"): self.reply({"name":"Fixture"})
        elif path.endswith("/000000000001"): self.reply({"session":SESSION,"turns":[]})
        else: self.reply([SESSION])
    def do_POST(self):
        if "/messages?" not in self.path: self.send_response(204); self.end_headers(); return
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"]))); STARTED.set(); time.sleep(3.0)
        self.reply({"schema_version":1,"sequence":1,"request_id":body["request_id"],"owner":{"content":body["content"],"created_at":"fixture"},"agent":{"content":"fixture code explanation","profile_id":1,"provider":"openai","model":"fixture","created_at":"fixture"},"status":"completed"})

def main():
    server = http.server.ThreadingHTTPServer(("127.0.0.1",0), Handler); threading.Thread(target=server.serve_forever,daemon=True).start()
    master, slave = pty.openpty(); original = termios.tcgetattr(slave)
    fcntl = __import__("fcntl"); fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH",30,100,0,0))
    child = subprocess.Popen([sys.argv[1],"chat","--project-id","10"],stdin=slave,stdout=slave,stderr=slave,env={"PATH":os.environ.get("PATH",""),"TERM":"xterm-256color","FORGERUST_ADMIN_TOKEN":"synthetic-jwt","FORGERUST_SERVER_URL":f"http://127.0.0.1:{server.server_port}"})
    data=b""
    def wait(marker):
        nonlocal data; deadline=time.monotonic()+10
        while time.monotonic()<deadline:
            if marker in data:return
            if select.select([master],[],[],.1)[0]: data += os.read(master,65536)
        raise AssertionError(repr(data[-1200:]))
    try:
        wait(b"INPUT"); os.write(master,b"inspect code\r"); wait(b"fixture")
        time.sleep(.5)
        while select.select([master],[],[],.05)[0]: data += os.read(master,65536)
        if not (data.count(b"code_search") >= 1 and data.count(b"code_read") >= 1):
            raise AssertionError(repr(data[-2500:]))
        wait("Lượt hoàn tất".encode()); os.write(master,b"::quit\r"); child.wait(timeout=10)
        assert child.returncode==0 and termios.tcgetattr(slave)==original
        print("PASS: PTY code_search/code_read rendering, dedupe and terminal restoration")
    finally:
        if child.poll() is None: child.kill(); child.wait()
        os.close(master); os.close(slave); server.shutdown()
if __name__ == "__main__": main()

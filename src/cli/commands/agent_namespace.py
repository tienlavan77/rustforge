"""Network-namespace loopback relays and adapter lifetime owner.
Relay loopback trong network namespace và owner vòng đời adapter.
"""
import json
import os
import selectors
import socket
import subprocess
import sys
import threading


# Copy bounded chunks between namespace loopback and the one mounted Unix broker.
# Chuyển chunk bounded giữa loopback namespace và Unix broker duy nhất.
def relay(peer, route, permits):
    try:
        with peer, socket.socket(socket.AF_UNIX) as upstream:
            upstream.settimeout(30)
            upstream.connect("/run/forgerust-broker")
            upstream.sendall(route.encode("ascii") + b"\n")
            peer.setblocking(False)
            upstream.setblocking(False)
            with selectors.DefaultSelector() as selected:
                selected.register(peer, selectors.EVENT_READ, upstream)
                selected.register(upstream, selectors.EVENT_READ, peer)
                while True:
                    for key, _ in selected.select(30):
                        chunk = key.fileobj.recv(8192)
                        if not chunk:
                            return
                        destination = key.data
                        destination.settimeout(30)
                        destination.sendall(chunk)
                        destination.setblocking(False)
    except OSError:
        pass
    finally:
        permits.release()


# Serve a namespace-local fixed port; no arbitrary connect target is accepted.
# Phục vụ cổng cố định trong namespace; không nhận target connect tùy ý.
def serve(listener, route):
    permits = threading.BoundedSemaphore(4)
    while True:
        peer, _ = listener.accept()
        if not permits.acquire(False):
            peer.close()
            continue
        threading.Thread(target=relay, args=(peer, route, permits), daemon=True).start()


# Start fixed relays before the adapter, retaining its ACP stdin/stdout unchanged.
# Mở relay cố định trước adapter, giữ nguyên stdin/stdout ACP.
def main():
    config = json.loads(sys.argv[1])
    for port, route in [(18080, "gateway")] + ([(config["mcp"], "mcp")] if config["mcp"] else []):
        listener = socket.socket()
        listener.bind(("127.0.0.1", port))
        listener.listen(4)
        threading.Thread(target=serve, args=(listener, route), daemon=True).start()
    os.environ["CODEX_CONFIG"] = json.dumps({
        "model": config["model"],
        "model_provider": "forgerust_gateway",
        "model_providers": {"forgerust_gateway": {
            "name": "ForgeRust isolated gateway",
            "base_url": "http://127.0.0.1:18080/v1",
            "wire_api": "responses",
            "requires_openai_auth": False
        }},
        "approval_policy": "never",
        "sandbox_mode": "read-only",
        "mcp_servers": {},
        "features": {"shell_tool": False, "exec_policy": False, "multi_agent": False}
    })
    os.environ["MODEL_PROVIDER"] = "forgerust_gateway"
    os.environ["INITIAL_AGENT_MODE"] = "read-only"
    os.environ["NO_BROWSER"] = "1"
    os.environ["CODEX_PATH"] = "/runtime/node_modules/@openai/codex-linux-x64/vendor/x86_64-unknown-linux-musl/bin/codex"
    child = subprocess.Popen([config["node"], "/runtime/node_modules/@agentclientprotocol/codex-acp/dist/index.js"])
    return child.wait()


if __name__ == "__main__":
    sys.exit(main())

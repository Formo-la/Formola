#!/usr/bin/python3
"""Pinned, isolated discovery only. Run via check_opencode.sh --lease."""
import base64
import errno
import http.client
import json
import os
from pathlib import Path
import re
import secrets
import select
import socket
import subprocess
import sys
import time

LIST = "/api/mcp?directory=/work"
LOG = Path.home() / ".local/share/opencode/log/opencode.log"


def require(condition):
    if not condition:
        raise ValueError("private discovery failed")


def snapshot(port, authorization, timeout):
    # Never follow redirects, inherit HTTP proxies or accept a remote address.
    connection = http.client.HTTPConnection("127.0.0.1", port, timeout=timeout)
    try:
        headers = {"Authorization": authorization} if authorization else {}
        connection.request("GET", LIST, headers=headers)
        response = connection.getresponse()
        if not authorization:
            require(response.status == 401)
            return
        require(response.status == 200)
        body = response.read(16385)
        require(len(body) <= 16384)
        servers = json.loads(body)["data"]
        if servers == []:
            return "empty"
        require(isinstance(servers, list) and len(servers) == 1)
        require(servers[0]["name"] == "formola")
        state = servers[0]["status"]["status"]
        require(state in {"connected", "pending"})
        return state
    finally:
        connection.close()


def discover(label, sample):
    require(Path.cwd() == Path("/work") and Path.home() == Path("/home/test"))
    require({name for _, name in socket.if_nameindex()} == {"lo"})
    require(label in {"control", "bridge"})
    expected = 1 if label == "control" else 2
    start = time.monotonic()
    deadline = start + 60

    def remaining():
        seconds = deadline - time.monotonic()
        require(seconds > 0)
        return seconds

    # Match the official standalone launcher. The random lease exists only
    # inside this fresh namespace. It conveys no Formola authority.
    password = secrets.token_urlsafe(32)
    env = dict(os.environ, OPENCODE_PASSWORD=password)
    auth = "Basic " + base64.b64encode(("opencode:" + password).encode()).decode()
    child = subprocess.Popen(["opencode", "serve", "--stdio", "--port", "0"], env=env,
                             stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                             stderr=subprocess.DEVNULL)
    try:
        require(select.select([child.stdout], [], [], remaining())[0])
        url = json.loads(child.stdout.readline(4096))["url"]
        match = re.fullmatch(r"http://127\.0\.0\.1:([1-9][0-9]{0,4})/?", url)
        require(match and 0 < int(match[1]) <= 65535)
        port = int(match[1])
        snapshot(port, None, remaining())
        sample["auth_required"] = True
        while True:
            require(child.poll() is None)
            state = snapshot(port, auth, remaining())
            sample[state] = sample.get(state, 0) + 1
            if state == "connected":
                break
            time.sleep(min(remaining(), 0.25))
        sample["ready_ms"] = round((time.monotonic() - start) * 1000)
        # Verify with the original consumer, connected only to our live child.
        result = subprocess.run(["opencode", "mcp", "list", "--server", url],
                                env=env, capture_output=True, timeout=remaining())
        output = result.stdout + result.stderr
        require(result.returncode == 0 and re.search(rb"\bformola\s+connected\b", output))
        require(b"No MCP servers configured" not in output)
        require(child.poll() is None)
        require(snapshot(port, auth, remaining()) == "connected")
        remaining()
        count = re.findall(r'message="mcp connected" server=formola tools=(\d+) ', LOG.read_text())
        require(count == [str(expected)])
        sample["verified_tools"] = expected
    finally:
        child.stdin.close()
        try:
            sample["exit"] = child.wait(timeout=15)
        except subprocess.TimeoutExpired:
            child.kill()
            child.wait()
            raise
        child.stdout.close()
    require(sample["exit"] == 0)
    with socket.socket() as endpoint:
        endpoint.settimeout(2)
        require(endpoint.connect_ex(("127.0.0.1", port)) == errno.ECONNREFUSED)
    sample["closed"] = True


if __name__ == "__main__":
    report = {"profile": sys.argv[1], "ready": False}
    try:
        discover(sys.argv[1], report)
        report["ready"] = True
    except (OSError, ValueError, TypeError, KeyError, subprocess.TimeoutExpired, http.client.HTTPException):
        pass
    print(json.dumps(report), flush=True)
    sys.exit(0 if report["ready"] else 42)

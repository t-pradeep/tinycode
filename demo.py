#!/usr/bin/env python3
"""Try tinycode without an API key: runs it against a fake Claude on this computer.

The replies are scripted, not AI. The file, the command and the approval prompts are real.
"""
import http.server
import json
import os
import subprocess
import sys
import threading
import time

FILE = "tinycode_demo.py"
PYTHON = "python" if os.name == "nt" else "python3"
CODE = """\
primes = []
n = 2
while len(primes) < 20:
    if all(n % p for p in primes if p * p <= n):
        primes.append(n)
    n += 1
print(*primes)
"""


def text(words):
    deltas = [{"type": "text_delta", "text": w + " "} for w in words.split(" ")]
    return {"type": "text", "text": ""}, deltas


def tool(name, tool_input):
    start = {"type": "tool_use", "id": f"toolu_{time.time_ns()}", "name": name, "input": {}}
    return start, [{"type": "input_json_delta", "partial_json": json.dumps(tool_input)}]


def reply(messages):
    """Picks the next scripted step from the tool results since the user's last message."""
    results = []
    for message in reversed(messages):
        content = message["content"]
        if message["role"] == "user":
            if isinstance(content, str) or content[0]["type"] != "tool_result":
                break
            results.insert(0, content[0])
    if results and results[-1].get("is_error"):
        return [text("[demo] That step was declined or failed, so I stopped.")], "end_turn"
    if not results:
        step = tool("str_replace_based_edit_tool", {"command": "create", "path": FILE, "file_text": CODE})
        return [text("[demo] I'll write a prime number program in Python, then run it."), step], "tool_use"
    if len(results) == 1:
        return [tool("bash", {"command": f"{PYTHON} {FILE}"})], "tool_use"
    output = results[-1]["content"]
    if not isinstance(output, str):
        output = output[0]["text"]
    return [text(f"[demo] It works. The program printed: {output.strip()}")], "end_turn"


class FakeClaude(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def send(self, event):
        self.wfile.write(f"event: {event['type']}\ndata: {json.dumps(event)}\n\n".encode())

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["content-length"])))
        blocks, stop = reply(body["messages"])
        self.send_response(200)
        self.send_header("content-type", "text/event-stream")
        self.end_headers()
        self.send({"type": "message_start", "message": {
            "id": "msg_demo", "type": "message", "role": "assistant", "model": body["model"], "content": [],
            "stop_reason": None, "stop_sequence": None, "usage": {"input_tokens": 0, "output_tokens": 0}}})
        for index, (start, deltas) in enumerate(blocks):
            self.send({"type": "content_block_start", "index": index, "content_block": start})
            for delta in deltas:
                time.sleep(0.03)
                self.send({"type": "content_block_delta", "index": index, "delta": delta})
            self.send({"type": "content_block_stop", "index": index})
        self.send({"type": "message_delta", "delta": {"stop_reason": stop, "stop_sequence": None},
                   "usage": {"output_tokens": 0}})
        self.send({"type": "message_stop"})


server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), FakeClaude)
threading.Thread(target=server.serve_forever, daemon=True).start()
# The dummy key also keeps a real one from being used here.
env = {**os.environ, "ANTHROPIC_BASE_URL": f"http://127.0.0.1:{server.server_port}", "ANTHROPIC_API_KEY": "demo"}
print("DEMO: scripted replies, not AI. Type anything, and answer y to each question.\n")
# The Windows download keeps the program next to this file.
beside = os.path.join(os.path.dirname(os.path.abspath(__file__)), "tinycode.exe")
program = beside if os.name == "nt" and os.path.exists(beside) else "tinycode"
try:
    sys.exit(subprocess.call([program, *sys.argv[1:]], env=env))
except FileNotFoundError:
    sys.exit("tinycode is not installed: run `cargo install --path .` in its folder")
except KeyboardInterrupt:
    sys.exit(130)

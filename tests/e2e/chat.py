"""A chat in a real terminal session: tools, approvals, an API error and the request format.

Usage: chat.py PROGRAM. Keep reading the terminal while waiting: macOS blocks a program whose output
is not read, which looks like a hang.
"""
import http.server, json, os, pty, re, select, signal, sys, tempfile, threading, time
BIN, PROJ = os.path.abspath(sys.argv[1]), tempfile.mkdtemp()
seen = []
def sse(blocks, stop):
    ev = [{"type":"message_start","message":{"id":"m","type":"message","role":"assistant","model":"claude-opus-5-5","content":[],"stop_reason":None,"stop_sequence":None,"usage":{"input_tokens":5,"output_tokens":1,"cache_read_input_tokens":7,"cache_creation_input_tokens":3}}}]
    for i,(start,deltas) in enumerate(blocks):
        ev.append({"type":"content_block_start","index":i,"content_block":start})
        ev += [{"type":"content_block_delta","index":i,"delta":d} for d in deltas]
        ev.append({"type":"content_block_stop","index":i})
    ev += [{"type":"message_delta","delta":{"stop_reason":stop,"stop_sequence":None},"usage":{"output_tokens":9}},{"type":"message_stop"}]
    return "".join(f"event: {e['type']}\ndata: {json.dumps(e)}\n\n" for e in ev).encode()
text = lambda t: ({"type":"text","text":""},[{"type":"text_delta","text":w} for w in t])
think = lambda t: ({"type":"thinking","thinking":"","signature":""},[{"type":"thinking_delta","thinking":t},{"type":"signature_delta","signature":"s"}])
tool = lambda i,n,a: ({"type":"tool_use","id":i,"name":n,"input":{}},[{"type":"input_json_delta","partial_json":json.dumps(a)}])
E="str_replace_based_edit_tool"
script = [
 sse([think(""),think("Writing the file."),tool("a",E,{"command":"create","path":"hi.py","file_text":"print('hello')\n"})],"tool_use"),
 sse([tool("b","bash",{"command":"python3 hi.py; echo key=$ANTHROPIC_API_KEY"})],"tool_use"),
 sse([text(["It ","works."])],"end_turn"),
 None,
 sse([tool("c",E,{"command":"create","path":"hi.py","file_text":"gone"})],"tool_use"),
 sse([text(["OK, ","left alone."])],"end_turn"),
]
class H(http.server.BaseHTTPRequestHandler):
    protocol_version="HTTP/1.1"
    def log_message(self,*a): pass
    def do_POST(self):
        seen.append((self.path,dict(self.headers),json.loads(self.rfile.read(int(self.headers["content-length"])))))
        body = script[min(len(seen)-1,len(script)-1)]
        code = 200
        if body is None: code,body = 400,json.dumps({"type":"error","error":{"type":"invalid_request_error","message":"fake failure"}}).encode()
        self.send_response(code); self.send_header("content-type","text/event-stream" if code==200 else "application/json")
        self.send_header("content-length",str(len(body))); self.end_headers(); self.wfile.write(body)
srv = http.server.ThreadingHTTPServer(("127.0.0.1",0),H); threading.Thread(target=srv.serve_forever,daemon=True).start()
pid,fd = pty.fork()
if pid==0:
    os.chdir(PROJ); os.environ.update(ANTHROPIC_BASE_URL=f"http://127.0.0.1:{srv.server_port}",ANTHROPIC_API_KEY="sk-fake",TERM="xterm",HOME=PROJ)
    os.execv(BIN,[BIN])
log=""
def late(*_):
    os.kill(pid,signal.SIGKILL); print(log); os._exit(99)
signal.signal(signal.SIGALRM,late); signal.alarm(60)
rest=""
def until(s,t=15):
    # Keep what follows `s`: the next prompt can arrive in the same read.
    global log, rest; end=time.time()+t
    while s not in rest:
        if time.time()>end: print(log+rest); sys.exit(f"TIMEOUT waiting for {s!r}")
        if select.select([fd],[],[],.2)[0]: rest+=os.read(fd,65536).decode(errors="replace")
    done=rest.index(s)+len(s); log+=rest[:done]; rest=rest[done:]
send=lambda s: os.write(fd,s.encode())
until("> "); send("make a hello script\r"); until("until you exit] "); send("a\r")
until("works."); until("> "); send("again\r"); until("fake failure"); until("> ")
send("overwrite it\r"); until("[y/N] "); send("a\r"); until("left alone."); until("> "); send("/exit\r")
while True:
    try: chunk=os.read(fd,65536)
    except OSError: break
    if not chunk: break
    log+=chunk.decode(errors="replace")
_,status,ru = os.wait4(pid,0)
print(re.sub(r"\x1b\[\??[0-9;]*[A-Za-z]","",log).replace("\r",""))
last = json.dumps(seen[-1][2])
checks = {
 "exit 0": status==0,
 "file kept after declined overwrite": open(PROJ+"/hi.py").read()=="print('hello')\n",
 "command output sent back": "hello\\nkey=\\n" in last,
 "API key hidden from commands": "key=sk-fake" not in last,
 "history survives an API error": [m["role"] for m in seen[-1][2]["messages"]]==["user","assistant","user","assistant","user","assistant","user","user","assistant","user"],
 "thinking replayed with signature": '"signature": "s"' in last,
 "beta headers": all(b in {k.lower():v for k,v in seen[0][1].items()}.get("anthropic-beta","") for b in ("server-side-fallback-2026-07-01","thinking-display-updates-2026-08-18")),
}
for k,v in checks.items(): print("PASS" if v else "FAIL",k)
print(f"peak memory {ru.ru_maxrss/1e6:.1f} MB, CPU {ru.ru_utime+ru.ru_stime:.3f} s")
sys.exit(not all(checks.values()))

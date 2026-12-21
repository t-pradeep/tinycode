"""The settings file, API key, model choice, options and Ctrl-C. Usage: settings.py PROGRAM"""
import http.server,json,os,pty,re,select,signal,stat,subprocess,sys,tempfile,threading,time
BIN=os.path.abspath(sys.argv[1]); T=tempfile.mkdtemp()
for d in ("home","proj","bin"): os.makedirs(f"{T}/{d}")
# A stand-in for macOS `open`, so no editor window appears.
open(f"{T}/bin/open","w").write(f'#!/bin/sh\necho "$@" > {T}/opened\n'); os.chmod(f"{T}/bin/open",0o755)
seen=[]
class H(http.server.BaseHTTPRequestHandler):
    def log_message(self,*a): pass
    def do_POST(self):
        b=json.loads(self.rfile.read(int(self.headers["content-length"]))); seen.append((dict((k.lower(),v) for k,v in self.headers.items()),b))
        m=b["messages"][-1]["content"]; last=m if isinstance(m,str) else json.dumps(m)
        self.send_response(200); self.send_header("content-type","text/event-stream"); self.end_headers()
        def s(e): self.wfile.write(f"event: {e['type']}\ndata: {json.dumps(e)}\n\n".encode())
        s({"type":"message_start","message":{"id":"m","type":"message","role":"assistant","model":b["model"],"content":[],"stop_reason":None,"stop_sequence":None,"usage":{"input_tokens":1,"output_tokens":1}}})
        stop="end_turn"
        if "run slow" in last:
            stop="tool_use"; s({"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"t","name":"bash","input":{}}})
            s({"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":json.dumps({"command":"sleep 31.7"})}})
        else:
            s({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}})
            s({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"answer-"+str(len(seen))}})
            if "talk slow" in last: time.sleep(20)
        try:
            s({"type":"content_block_stop","index":0}); s({"type":"message_delta","delta":{"stop_reason":stop,"stop_sequence":None},"usage":{"output_tokens":1}}); s({"type":"message_stop"})
        except OSError: pass
srv=http.server.ThreadingHTTPServer(("127.0.0.1",0),H); srv.daemon_threads=True; threading.Thread(target=srv.serve_forever,daemon=True).start()
env={"HOME":f"{T}/home","PATH":f"{T}/bin:/usr/bin:/bin","TERM":"xterm","ANTHROPIC_BASE_URL":f"http://127.0.0.1:{srv.server_port}"}
conf=f"{T}/home/.tinycode.conf"
run=lambda *a,**k: subprocess.run([BIN,*a],env={**env,**k},cwd=f"{T}/proj",stdin=subprocess.DEVNULL,capture_output=True,text=True,timeout=20)
def chat(steps):
    pid,fd=pty.fork()
    if pid==0: os.chdir(f"{T}/proj"); os.execve(BIN,[BIN],env)
    st={"log":""}
    def late(*_): os.kill(pid,signal.SIGKILL); print(repr(st["log"][-1500:]),"\nTIMEOUT",flush=True); os._exit(99)
    signal.signal(signal.SIGALRM,late); signal.alarm(20); pos=0
    def read():
        try: c=os.read(fd,65536)
        except OSError: return False
        st["log"]+=c.decode(errors="replace"); return bool(c)
    for want,send in steps:
        while want not in st["log"][pos:]:
            if not read(): print(st["log"]); sys.exit(f"ended before {want!r}")
        pos=st["log"].index(want,pos)+len(want); end=time.time()+(1.2 if send=="WAIT" else .15)
        while time.time()<end:
            if select.select([fd],[],[],.05)[0]: read()
        os.write(fd,b"" if send=="WAIT" else send.encode())
    while read(): pass
    code=os.waitstatus_to_exitcode(os.wait4(pid,0)[1]); signal.alarm(0); return code,re.sub(r"\x1b\[\??[0-9;]*[A-Za-z]","",st["log"]).replace("\r","")
ok={}
r=run("hi"); ok["no key: clear message, nothing sent"]=r.returncode==1 and "tinycode --config" in r.stderr and not seen
r=run("--config"); time.sleep(.3); ok["--config creates and opens a private file"]=r.returncode==0 and stat.S_IMODE(os.stat(conf).st_mode)==0o600 and conf in open(f"{T}/opened").read()
t=open(conf).read().replace("model = opus","model = sonnet").replace("api_key =","api_key = sk-from-file"); open(conf,"w").write(t)
run("--config"); ok["--config keeps existing settings"]=open(conf).read()==t
r=run("hi"); h,b=seen[-1]; ok["key and model from the file"]=r.returncode==0 and h.get("authorization")=="Bearer sk-from-file" and b["model"]=="claude-sonnet-5-5"
run("hi",ANTHROPIC_API_KEY="sk-env"); ok["environment key wins"]=seen[-1][0].get("authorization")=="Bearer sk-env"
run("--model","fable","hi"); ok["--model wins"]=seen[-1][1]["model"]=="claude-fable-5-2" and seen[-1][1]["output_config"]["effort"]=="high"
n=len(seen); r=run("--version"); ok["unknown option is not sent"]=r.returncode==1 and len(seen)==n
code,log=chat([("> ","hello\r"),("answer","") ,("> ","/model\r"),("NAME",""),("> ","/model haiku\r"),("Now using haiku.",""),("> ","talk slow\r"),("answer","\x03"),("[stopped]",""),
  ("> ","run slow\r"),("exit] ","y\r"),("","WAIT"),("","\x03"),("[stopped]",""),("> ","last\r"),("answer",""),("> ","/exit\r")])
print(log); h,b=seen[-1]
ok["chat exits cleanly"]=code==0
ok["model switched, chat kept"]=b["model"]=="claude-haiku-5-5" and b["messages"][0]["content"]=="hello" or "hello" in json.dumps(b["messages"][0])
ok["haiku gets no progress-notes beta"]="updates" not in h["anthropic-beta"]
ok["Ctrl-C twice, chat kept and noted"]=json.dumps(b["messages"]).count("The user stopped you")==2
time.sleep(.3); ok["stopped command is gone"]=subprocess.run(["pgrep","-f","sleep 31.7"],capture_output=True).returncode==1
ok["key not in output"]="sk-from-file" not in log
for k,v in ok.items(): print("PASS" if v else "FAIL",k)
sys.exit(not all(ok.values()))

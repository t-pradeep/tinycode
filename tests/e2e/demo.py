"""Runs ../../demo.py as a user would. Usage: demo.py PROGRAM"""
import os,pty,re,signal,sys,tempfile
DEMO=os.path.abspath(os.path.join(os.path.dirname(__file__),"..","..","demo.py"))
os.environ["PATH"]=os.path.dirname(os.path.abspath(sys.argv[1]))+os.pathsep+os.environ["PATH"]
os.chdir(tempfile.mkdtemp()); os.environ["HOME"]=os.getcwd()
def session(args, steps):
    pid,fd=pty.fork()
    if pid==0: os.execvp("python3",["python3",DEMO,*args])
    def late(*_): os.kill(pid,signal.SIGKILL); print(log,"\nTIMEOUT"); os._exit(99)
    signal.signal(signal.SIGALRM,late); signal.alarm(25); log=""; pos=0
    def read():
        nonlocal log
        try: c=os.read(fd,65536)
        except OSError: return False
        log+=c.decode(errors="replace"); return bool(c)
    for want,send in steps:
        while want not in log[pos:]:
            if not read(): print(log); sys.exit(f"ended before {want!r}")
        pos=log.index(want,pos)+len(want); os.write(fd,send.encode())
    while read(): pass
    code=os.waitstatus_to_exitcode(os.wait4(pid,0)[1]); signal.alarm(0)
    return code,re.sub(r"\x1b\[\??[0-9;]*[A-Za-z]","",log).replace("\r","")
c1,l1=session([],[("> ","make primes\r"),("exit] ","y\r"),("exit] ","y\r"),("printed:",""),("> ","again\r"),("[y/N] ","\r"),("so I stopped",""),("> ","/exit\r")])
print(l1); c2,l2=session(["hello"],[("[y/N] ","y\r"),("exit] ","n\r")])
ok={"chat exits 0":c1==0,"primes printed":"61 67 71" in l1.split("printed:")[1],"decline stops":"so I stopped" in l1,"file is real":os.path.exists("tinycode_demo.py"),"one-shot decline":c2==0 and "so I stopped" in l2}
for k,v in ok.items(): print("PASS" if v else "FAIL",k)
sys.exit(not all(ok.values()))

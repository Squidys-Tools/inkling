"""Updates while only inkling's background service runs, and while the app is open with it."""
import json,re,winreg
from timing import *
old,n1,n2=sys.argv[1:4]
LOG=os.path.join(os.environ["TEMP"],"inkling-setup.log");LIB=os.path.join(os.environ["TEMP"],"lib");TRAY=os.path.join(INST,"resources","companion","inkling-companion.exe")
RUN=r"Software\Microsoft\Windows\CurrentVersion\Run"
def say(*x): print(*x,flush=True)
bad=[]
def check(n,ok): say("PASS" if ok else "FAIL",n); (None if ok else bad.append(n))
def head(s): say("\n=====",s)
def setup_log():
    t=open(LOG).read() if os.path.exists(LOG) else "";
    if t: os.remove(LOG)
    say(t);return t
def app_log():
    p=os.path.join(LIB,"logs","inkling.log");return open(p,encoding="utf8",errors="replace").read() if os.path.exists(p) else ""
def closes(): return app_log().count("library process closed")
def tray(): return {q for q,(n,_) in procs().items() if n=="inkling-companion.exe"}
def entry():
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER,RUN) as k: return winreg.QueryValueEx(k,"inkling companion")[0]
    except OSError: return None
C=ctypes.WinDLL("kernel32",use_last_error=True);C.CreateFileW.restype=w.HANDLE
def hold(p): return C.CreateFileW(p,0x80000000,1,None,3,0,None)
def free(h): C.CloseHandle(w.HANDLE(h))
def only_service(t=60):
    "the tray is up and no app window is"
    ok=wait(lambda:len(tray())==1 and len(apps())>=1 and not windows(),t);time.sleep(4);return ok and len(tray())==1 and bool(apps())
def run(exe,*a): t=time.perf_counter();c=subprocess.run([exe,"/S",*a]).returncode;s=round(time.perf_counter()-t,1);say("exit",c,s,"s",ver());return c,s
def background(): subprocess.Popen([EXE,"--background","--user-data-dir="+LIB],cwd=os.environ["TEMP"],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
def unforced(log): return "stopped=0" in log and not re.search(r"stopped=[1-9]",log)
def finish():
    say(app_log()[-6000:]);say("\nFAILED" if bad else "\nALL PASS",bad);sys.exit(bool(bad))

head("an old companion becomes the service")
os.makedirs(LIB,exist_ok=True);subprocess.run([old,"/S"])
json.dump({"enabled":True},open(os.path.join(LIB,"companion.json"),"w"))
with winreg.CreateKey(winreg.HKEY_CURRENT_USER,RUN) as k: winreg.SetValueEx(k,"inkling companion",0,winreg.REG_SZ,f'"{TRAY}" --library-directory "{LIB}" --inkling-executable "{EXE}" --no-wake')
subprocess.Popen(entry());time.sleep(3);a=tray();say("old companion",a);c,_=run(n1,"--updated");setup_log()
check("updated",c==0 and ver().endswith(".1"));check("service took over",only_service() and not(tray()&a));say(entry());check("login entry is inkling's","--background" in (entry() or ""))
if bad: finish()

for name,exe,end in (("only the service runs, installer started by hand like the setup window",n2,".2"),("only the service runs, update",n1,".1")):
    head(name);n=closes();a=tray();args=["--updated"] if "update" in name else []
    c,s=run(exe,*args);l=setup_log();check("installed",c==0 and ver().endswith(end));check("closed by itself",unforced(l) and closes()==n+1);check("no long wait",s<14)
    if args: check("service is back",only_service() and not(tray()&a))
    else: background();check("service starts",only_service())

head("only the service runs, a file held open: undone and the service is back")
a=tray();h=hold(os.path.join(INST,"resources","app.asar"));c,_=run(n2,"--updated");setup_log();free(h);check("undone",c==7 and ver().endswith(".1"));check("service is back",only_service() and not(tray()&a))

head("the app is open and keeps the service")
subprocess.Popen([EXE,"--user-data-dir="+LIB],cwd=os.environ["TEMP"],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL);wait(lambda:windows(),60);time.sleep(4);n=closes();r=update(n2);say(r);l=setup_log()
check("installed",r["exit"]==0 and ver().endswith(".2"));check("closed by itself",unforced(l) and closes()>=n+1);check("window is back",r["window"] is not None)
subprocess.run(["taskkill","/F","/IM","inkling.exe"],capture_output=True);time.sleep(2);background();check("service starts",only_service())

HELP=os.path.join(INST,"resources","bin","inkling-install.exe");COPY=os.path.join(INST,".update","inkling-install.exe")
def switch(exe):
    c=subprocess.run([HELP,"prepare","--from",exe,"--to",INST]).returncode;say("prepare",c)
    t=time.perf_counter();c=subprocess.run([COPY,"switch","--from",exe,"--to",INST]).returncode;say("switch",c,round(time.perf_counter()-t,1),"s");return c
head("prepared, installed on quit, a file held open: the service is back")
a=tray();h=hold(os.path.join(INST,"resources","app.asar"));c=switch(n1);free(h);l=setup_log();check("undone",c==7);check("closed by itself",unforced(l));check("service is back",only_service() and not(tray()&a))
head("prepared, installed on quit")
a=tray();n=closes();c=switch(n1);l=setup_log();check("installed",c==0);check("closed by itself",unforced(l) and closes()==n+1);check("service is back",wait(lambda:tray() and not(tray()&a),40) and only_service());check("registered",ver().endswith(".1"));check("no leftovers",wait(lambda:not os.path.exists(os.path.join(INST,".update")),10))
head("uninstall");subprocess.run([os.path.join(INST,"Uninstall inkling.exe"),"/S"]);time.sleep(15);check("gone",not tray() and not apps() and not os.path.exists(EXE));check("login entry gone",entry() is None)
finish()

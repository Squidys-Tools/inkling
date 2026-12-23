import glob,winreg
from timing import *
old,n1,n2=sys.argv[1:4];LOG=os.path.join(os.environ["TEMP"],"inkling-setup.log")
def say(*x): print(*x,flush=True)
def tail():
    if os.path.exists(LOG): say(open(LOG).read());os.remove(LOG)
def inst(x,*a): t=time.perf_counter();c=subprocess.run([x,"/S",*a]).returncode;say("exit",c,round(time.perf_counter()-t,1),"s",ver(),size(INST));tail();return c
def head(s): say("\n=====",s)
bad=[]
def check(n,ok): say("PASS" if ok else "FAIL",n); (None if ok else bad.append(n))
C=ctypes.WinDLL("kernel32",use_last_error=True);C.CreateFileW.restype=w.HANDLE
def hold(p,share,flags=0,access=0x80000000): h=C.CreateFileW(p,access,share,None,3,flags,None);say("held",h);return h
SM=os.path.join(os.environ["APPDATA"],"Microsoft","Windows","Start Menu","Programs","inkling.lnk")
def proto():
    try: return winreg.QueryValue(winreg.HKEY_CURRENT_USER,r"Software\Classes\inkling\shell\open\command")
    except OSError: return None
def runonce():
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER,r"Software\Microsoft\Windows\CurrentVersion\RunOnce") as k: return winreg.QueryValueEx(k,"inkling update recovery")[0]
    except OSError: return None
head("first install");check("installs",inst(n1)==0);check("start menu",os.path.exists(SM));say("proto",proto());check("no leftovers",not os.path.exists(os.path.join(INST,".update")))
head("same version again");check("again",inst(n1)==0)
head("a program with its folder in the install folder")
f=subprocess.Popen(["ping","-n","300","127.0.0.1"],cwd=INST,stdout=subprocess.DEVNULL);check("still updates",inst(n2,"--updated")==0 and ver().endswith(".2"));f.kill()
head("a file held open, app running: undone and app back")
start();h=hold(os.path.join(INST,"resources","app.asar"),1);r=update(n1);say(r);tail();check("undone",r["exit"]==7 and ver().endswith(".2"));check("app is back",r["window"] is not None);check("no runonce",runonce() is None);C.CloseHandle(w.HANDLE(h));kill()
head("the same update after the file is free");start();r=update(n1);say(r);tail();check("works",r["exit"]==0 and ver().endswith(".1"));kill()
head("cut short: helper killed during the swap")
import threading
h=hold(os.path.join(INST,"resources","app.asar"),1)
p=subprocess.Popen([n2,"/S","--updated"])
def j(): return os.path.exists(os.path.join(INST,".update","journal"))
wait(j,60);say("runonce",runonce());time.sleep(.3);subprocess.run(["taskkill","/F","/IM","inkling-install.exe"],capture_output=True);C.CloseHandle(w.HANDLE(h));say("exit",p.wait(),ver());tail()
check("recovered",not j() and ver().endswith(".1"));check("still starts",start());kill()
head("cut short with NSIS gone too, then the login recovery command")
h=hold(os.path.join(INST,"resources","app.asar"),1);p=subprocess.Popen([n2,"/S","--updated"]);wait(j,60);p.kill();subprocess.run(["taskkill","/F","/IM","inkling-install.exe"],capture_output=True);C.CloseHandle(w.HANDLE(h));cmd=runonce();say("runonce",cmd);check("runonce set",bool(cmd) and j())
if cmd: say(subprocess.run(cmd).returncode)
check("recovered at login",not j() and runonce() is None);tail();check("still starts",start());kill()
head("companion")
with winreg.CreateKey(winreg.HKEY_CURRENT_USER,r"Software\Microsoft\Windows\CurrentVersion\Run") as k: winreg.SetValueEx(k,"inkling companion",0,winreg.REG_SZ,f'"{INST}\\resources\\companion\\inkling-companion.exe" --library-directory "{os.environ["TEMP"]}\\lib" --no-wake')
comp=lambda:{q for q,(n,_) in procs().items() if n=="inkling-companion.exe"}
os.makedirs(os.environ["TEMP"]+"\\lib",exist_ok=True);subprocess.Popen(f'"{INST}\\resources\\companion\\inkling-companion.exe" --library-directory "{os.environ["TEMP"]}\\lib" --no-wake');time.sleep(2);a=comp();say(a);inst(n2,"--updated");time.sleep(2);b=comp();say(b);check("companion restarted once",len(b)==1 and not a&b)
head("back to an older version, then forward");c=inst(old);say(ver());check("downgrade",c==0 and ver().endswith(".130"));check("forward",inst(n1,"--updated")==0)
head("path command and uninstall")
subprocess.run(["cmd","/c",os.path.join(INST,"resources","bin","inkling.cmd"),"path","add"]);
def path():
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER,"Environment") as k:
        try:return winreg.QueryValueEx(k,"Path")[0]
        except OSError:return ""
say("path",path());check("path has it","inkling" in path().lower());subprocess.run([os.path.join(INST,"Uninstall inkling.exe"),"/S"]);time.sleep(12)
check("gone",not os.path.exists(INST) or size(INST)[0]==0);check("entry gone",ver() is None);check("shortcut gone",not os.path.exists(SM));check("path clean","programs\\inkling" not in path().lower());check("companion gone",not comp())
say("\nFAILED" if bad else "\nALL PASS",bad);sys.exit(bool(bad))

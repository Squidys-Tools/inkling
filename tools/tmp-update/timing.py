"""Times an in-app style update: close the app and start the installer together, wait for the new window."""
import os,subprocess,sys,time,ctypes
sys.path.insert(0,os.path.dirname(__file__))
from watch import *
u=ctypes.WinDLL("user32");CB=ctypes.WINFUNCTYPE(ctypes.c_int,w.HWND,w.LPARAM)
u.EnumWindows.argtypes=[CB,w.LPARAM];u.GetWindowThreadProcessId.argtypes=[w.HWND,ctypes.POINTER(w.DWORD)];u.IsWindowVisible.argtypes=[w.HWND];u.PostMessageW.argtypes=[w.HWND,w.UINT,w.WPARAM,w.LPARAM];u.GetClassNameW.argtypes=[w.HWND,ctypes.c_wchar_p,ctypes.c_int]
def windows():
    r=[]
    def f(h,_):
        p=w.DWORD();u.GetWindowThreadProcessId(h,ctypes.byref(p));c=ctypes.create_unicode_buffer(64);u.GetClassNameW(h,c,64)
        if c.value=="Chrome_WidgetWin_1" and u.IsWindowVisible(h): r.append((h,p.value))
        return 1
    u.EnumWindows(CB(f),0);return r
def apps(): return {p for p,(n,_) in procs().items() if n=="inkling.exe"}
def wait(f,t=90):
    e=time.perf_counter()+t
    while time.perf_counter()<e:
        if f(): return True
        time.sleep(.02)
    return False
EXE=os.path.join(INST,"inkling.exe")
def start(): 
    subprocess.Popen([EXE],cwd=os.environ["TEMP"],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL);ok=wait(lambda:any(p in apps() for _,p in windows()));time.sleep(4);return ok
def kill(): subprocess.run(["taskkill","/F","/IM","inkling.exe"],capture_output=True);time.sleep(.5)
def ver():
    import winreg
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER,r"Software\Microsoft\Windows\CurrentVersion\Uninstall") as k:
        i=0
        while True:
            try:s=winreg.OpenKey(k,winreg.EnumKey(k,i))
            except OSError:return None
            i+=1
            try:
                if "inkling" in winreg.QueryValueEx(s,"DisplayName")[0]: return winreg.QueryValueEx(s,"DisplayVersion")[0]
            except OSError:pass
def update(exe):
    old=apps();t0=time.perf_counter();T=lambda:round(time.perf_counter()-t0,2)
    p=subprocess.Popen([exe,"--updated","/S","--force-run"])
    for h,pid in windows():
        if pid in old: u.PostMessageW(h,16,0,0)
    wait(lambda:not(apps()&old));closed=T();wait(lambda:apps()-old);again=T();ok=wait(lambda:any(p in apps()-old for _,p in windows()));shown=T();code=p.wait();return dict(closed=closed,started=again,window=shown if ok else None,exit=code,installer=T(),version=ver())

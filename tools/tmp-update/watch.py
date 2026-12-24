"""Runs an installer and logs phases: child processes, staging sizes, install folder size."""
import ctypes, ctypes.wintypes as w, os, subprocess, sys, time
LOCAL=os.environ["LOCALAPPDATA"]; INST=os.path.join(LOCAL,"Programs","inkling"); CACHE=os.path.join(LOCAL,"inkling-updater","installer.exe")
class PE(ctypes.Structure):
    _fields_=[("dwSize",w.DWORD),("u",w.DWORD),("pid",w.DWORD),("h",ctypes.c_void_p),("m",w.DWORD),("t",w.DWORD),("ppid",w.DWORD),("p",ctypes.c_long),("f",w.DWORD),("exe",ctypes.c_wchar*260)]
k=ctypes.WinDLL("kernel32"); k.CreateToolhelp32Snapshot.restype=w.HANDLE
k.Process32FirstW.argtypes=[w.HANDLE,ctypes.POINTER(PE)];k.Process32NextW.argtypes=[w.HANDLE,ctypes.POINTER(PE)];k.CloseHandle.argtypes=[w.HANDLE]
def procs():
    s=k.CreateToolhelp32Snapshot(2,0);e=PE();e.dwSize=ctypes.sizeof(PE);r={}
    ok=k.Process32FirstW(s,ctypes.byref(e))
    while ok: r[e.pid]=(e.exe,e.ppid); ok=k.Process32NextW(s,ctypes.byref(e))
    k.CloseHandle(s);return r
def size(d):
    n=t=0;st=[d]
    while st:
        try:
            with os.scandir(st.pop()) as it:
                for x in it:
                    try:
                        if x.is_dir(): st.append(x.path)
                        else: n+=1;t+=x.stat().st_size
                    except OSError: pass
        except OSError: pass
    return n,round(t/1e6)
def run(cmd,temp=None,poll=0.1,extra=None,after=0):
    env=dict(os.environ)
    if temp: os.makedirs(temp,exist_ok=True); env["TEMP"]=env["TMP"]=temp
    tmp=env["TEMP"]; before=set(os.listdir(tmp)); base=procs(); t0=time.perf_counter()
    p=subprocess.Popen(cmd,env=env); last=None; seen={}; hook_done=False
    while True:
        code=p.poll(); t=time.perf_counter()-t0; now=procs()
        for pid in now.keys()-base.keys():
            if pid not in seen and now[pid][0].lower() not in("python.exe","conhost.exe"): seen[pid]=now[pid][0]; print(f"{t:7.2f} + {now[pid][0]} {pid} parent {now[pid][1]}",flush=True)
        for pid in list(seen):
            if seen[pid] and pid not in now: print(f"{t:7.2f} - {seen[pid]} {pid}",flush=True); seen[pid]=None
        st={}
        for d in os.listdir(tmp):
            if d not in before and os.path.isdir(os.path.join(tmp,d)):
                q=os.path.join(tmp,d)
                for s in ("app-64.7z",):
                    if os.path.exists(os.path.join(q,s)): st[s]=round(os.path.getsize(os.path.join(q,s))/1e6)
                for s in("7z-out","old-install"):
                    if os.path.isdir(os.path.join(q,s)): st[s]=size(os.path.join(q,s))
        st["inst"]=size(INST) if os.path.isdir(INST) else None
        st["cache"]=round(os.path.getsize(CACHE)/1e6) if os.path.exists(CACHE) else None
        if st!=last: print(f"{t:7.2f}   {st}",flush=True); last=st
        if extra and not hook_done: hook_done=extra(t,st)
        if code is not None: break
        time.sleep(poll)
    print(f"{time.perf_counter()-t0:7.2f} EXIT {code} exe={os.path.exists(os.path.join(INST,'inkling.exe'))} files={size(INST)}",flush=True)
    return code

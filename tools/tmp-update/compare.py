import json
from timing import *
a,b,n1,n2=sys.argv[1:5];LOG=os.path.join(os.environ["TEMP"],"inkling-setup.log")
def say(*x): print(*x,flush=True)
def tail():
    if os.path.exists(LOG): say(open(LOG).read());os.remove(LOG)
rows={"today":[],"new":[],"first new":[]}
subprocess.run([a,"/S"]);say("installed",ver(),"window",start())
for i in range(3):
    r=update(b);say("today",r);rows["today"].append(r);kill()
    if i<2: subprocess.run([a,"/S"]);start()
time.sleep(1);start();r=update(n1);say("first new",r);rows["first new"].append(r);tail();time.sleep(5)
say("files",size(INST),os.listdir(INST),"cache",os.path.getsize(CACHE)/1e6)
for i in range(4):
    r=update(n2 if i%2==0 else n1);say("new",r);rows["new"].append(r);tail();time.sleep(5)
for k,v in rows.items(): say(k,"window after",[r["window"] for r in v])
say("processes",[x for x in procs().values() if "inkling" in x[0]]);kill()

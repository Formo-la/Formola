"""Measure disposable synthetic workspaces, never an existing registry. Run on Linux."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import resource
import statistics
import subprocess as sp
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
PROFILE = Path(os.getenv("CARGO_TARGET_DIR",ROOT/"target")).resolve()/"release"
BIN = PROFILE/"formola"
SEED = PROFILE/"examples/store_perf"


def run(home,size,n):
    env={"FORMOLA_HOME":str(home)}
    def invoke(*args, data=b""):
        return json.loads(sp.check_output([BIN,*args,"--json"],env=env,input=data,
                                          timeout=60))["result"]
    workspace=invoke("workspace","create",data=b'{"name":"Core"}\n')["workspace"]
    invoke("workspace","select",workspace)
    key=json.loads((home/"registry.json").read_bytes())["stores"][workspace]
    raw=sp.check_output([SEED,size,home/(key+".sqlite"),workspace],env=env,timeout=3600)
    metrics=json.loads(raw)
    print(json.dumps(metrics),flush=True)
    expected=metrics["issues"]*4//5
    samples=[]
    def launch():
        start=time.perf_counter_ns()
        page=invoke("issue","list","--limit","50")
        elapsed=(time.perf_counter_ns()-start)//1000
        if len(page["items"])!=50 or page["counts"]["open"]!=expected:
            raise ValueError("Invalid launch result")
        return elapsed
    first=launch()
    for _ in range(n):
        samples.append(launch())
    # One child and one reader. Exclude the synthetic generator from child VmHWM.
    start=time.perf_counter_ns()
    with sp.Popen([BIN,"serve","--stdio"],env=env,stdin=sp.PIPE,stdout=sp.PIPE) as child:
        def read(method,params):
            m={"v":2,"method":method,"id":method.replace(".",""),"params":params}
            child.stdin.write(json.dumps(m).encode()+b"\n")
            child.stdin.flush()
            return json.loads(child.stdout.readline())["result"]
        hello=read("hello",{"workspace":workspace,"maxMinor":0,"require":["issue.list"]})
        if hello["workspace"]!=workspace:
            raise ValueError("Wrong binding")
        ready=(time.perf_counter_ns()-start)//1000
        if read("issue.list",{"limit":50})["counts"]["open"]!=expected:
            raise ValueError("Inconsistent counts")
        page=(time.perf_counter_ns()-start)//1000
        hwm=next((int(line.split()[1]) for line in Path(f"/proc/{child.pid}/status").read_text().splitlines()
                  if line.startswith("VmHWM:")),None)
        child.stdin.close()
        if child.wait(timeout=10):
            raise ValueError("Failed clean exit")
    return dict(command_sha256=hashlib.sha256(BIN.read_bytes()).hexdigest(), fixture=metrics,
                helper_hwm_kib=hwm, helper_hello_us=ready, helper_first_page_us=page,
                first_launch_after_generation_us=first, warm_launch_us=samples,
                warm_median_us=statistics.median(samples),
                warm_p95_us=sorted(samples)[(95*n+99)//100-1] if n>=20 else None,
                max_generator_or_cli_kib=resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss)


if __name__=="__main__":
    p=argparse.ArgumentParser()
    p.add_argument("size",choices=("S","M","L"))
    p.add_argument("--launches",type=int,default=100)
    args=p.parse_args()
    if not 1<=args.launches<=1000:
        p.error("launches out of range")
    with tempfile.TemporaryDirectory() as tmp:
        result=run(Path(tmp).resolve(),args.size,args.launches)
    out=ROOT/".local/evidence"
    out.mkdir(parents=True,exist_ok=True)
    data=json.dumps(result,indent=2,sort_keys=True).encode()+b"\n"
    key=hashlib.sha256(data).hexdigest()
    (out/(key+".json")).write_bytes(data)
    print(json.dumps({k:v for k,v in result.items() if k not in ["warm_launch_us","fixture"]}))
    print("evidence",key)

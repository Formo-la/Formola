"""Sample memory of the disposable probe browser process tree."""
import ctypes
import json
import select
import sys
import time

import psutil


class MacUsageV0(ctypes.Structure):
    # struct rusage_info_v0 in the macOS SDK's sys/resource.h
    _fields_ = [
        ("uuid", ctypes.c_uint8 * 16),
        ("before_footprint", ctypes.c_uint64 * 7),
        ("physical_footprint", ctypes.c_uint64),
        ("after_footprint", ctypes.c_uint64 * 2),
    ]


read_usage = None
if sys.platform == "darwin":
    read_usage = ctypes.CDLL("/usr/lib/libSystem.B.dylib").proc_pid_rusage
    read_usage.argtypes = [ctypes.c_int, ctypes.c_int, ctypes.POINTER(MacUsageV0)]
    read_usage.restype = ctypes.c_int


root = psutil.Process(int(sys.argv[1]))
roles = {root.pid: "browser"}
phase = "startup"
start = time.monotonic()
while True:
    begin = time.monotonic()
    if select.select([sys.stdin], [], [], 0)[0]:
        phase = sys.stdin.readline().strip()
        if phase == "stop" or not phase:
            break
    processes = [root, *root.children(recursive=True)]
    rss = uss = rss_denied = uss_denied = measured = 0
    footprint = footprint_denied = 0
    footprint_by_role = {}
    for process in processes:
        try:
            resident = process.memory_info().rss
        except psutil.NoSuchProcess:
            continue
        except psutil.AccessDenied:
            rss_denied += 1
            continue
        measured += 1
        rss += resident
        if read_usage is not None:
            usage = MacUsageV0()
            if read_usage(process.pid, 0, ctypes.byref(usage)) == 0:
                footprint += usage.physical_footprint
                if process.pid not in roles:
                    try:
                        role = next((arg.split("=", 1)[1] for arg in process.cmdline()
                                     if arg.startswith("--type=")), "other")
                        roles[process.pid] = role if role in {
                            "renderer", "gpu-process", "utility", "zygote",
                            "crashpad-handler",
                        } else "other"
                    except psutil.Error:
                        roles[process.pid] = "unknown"
                role = roles[process.pid]
                footprint_by_role[role] = (
                    footprint_by_role.get(role, 0) + usage.physical_footprint
                )
            else:
                footprint_denied += 1
        try:
            uss += process.memory_full_info().uss
        except psutil.Error:
            uss_denied += 1
    print(json.dumps(dict(ms=round((begin - start) * 1000), phase=phase,
                          summed_rss=rss if not rss_denied else None,
                          summed_uss=uss if not (rss_denied or uss_denied) else None,
                          mac_footprint=footprint if read_usage is not None
                          and not (rss_denied or footprint_denied) else None,
                          mac_footprint_by_role=footprint_by_role,
                          footprint_denied=footprint_denied,
                          processes=measured, rss_denied=rss_denied,
                          uss_denied=uss_denied)), flush=True)
    time.sleep(max(0, 0.1 - (time.monotonic() - begin)))

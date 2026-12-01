#!/usr/bin/env python3
"""How busy WebKit's web processes are: wake-ups and CPU time per second.

Usage: webload.py <seconds>    prints "<wake-ups/s> <CPU ms/s> <processes>"

Wake-ups are context switches summed over every thread. They barely depend
on how fast the machine is, which makes them the steadier measure on CI.
"""
import os
import sys
import time

HZ = os.sysconf("SC_CLK_TCK")


def web_pids():
    pids = []
    for pid in filter(str.isdigit, os.listdir("/proc")):
        try:
            # The kernel keeps 15 characters of the name.
            if open(f"/proc/{pid}/comm").read().strip() == "WebKitWebProces":
                pids.append(pid)
        except OSError:
            pass
    return pids


def sample(pids):
    switches = ticks = 0
    for pid in pids:
        try:
            tasks = os.listdir(f"/proc/{pid}/task")
        except OSError:
            continue
        for tid in tasks:
            try:
                stat = open(f"/proc/{pid}/task/{tid}/stat").read()
                fields = stat[stat.rfind(")") + 2:].split()
                ticks += int(fields[11]) + int(fields[12])
                for line in open(f"/proc/{pid}/task/{tid}/status"):
                    if "ctxt_switches" in line:
                        switches += int(line.split()[1])
            except OSError:
                pass
    return switches, ticks


seconds = float(sys.argv[1])
pids = web_pids()
s0, t0 = sample(pids)
time.sleep(seconds)
s1, t1 = sample(pids)
print(f"{max(0, s1 - s0) / seconds:.0f} {max(0, t1 - t0) * 1000 / HZ / seconds:.0f} {len(pids)}")

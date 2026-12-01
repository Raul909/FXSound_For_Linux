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
    """{(pid, tid): (context switches, CPU ticks)} for every thread."""
    threads = {}
    for pid in pids:
        try:
            tasks = os.listdir(f"/proc/{pid}/task")
        except OSError:
            continue
        for tid in tasks:
            try:
                stat = open(f"/proc/{pid}/task/{tid}/stat").read()
                fields = stat[stat.rfind(")") + 2:].split()
                switches = 0
                for line in open(f"/proc/{pid}/task/{tid}/status"):
                    if "ctxt_switches" in line:
                        switches += int(line.split()[1])
                threads[(pid, tid)] = (switches, int(fields[11]) + int(fields[12]))
            except OSError:
                pass
    return threads


seconds = float(sys.argv[1])
pids = web_pids()
before = sample(pids)
time.sleep(seconds)
after = sample(pids)
# Per thread: a thread that exited in between must not cancel out another's
# work, and one that started counts in full.
switches = sum(s - before.get(k, (0, 0))[0] for k, (s, _) in after.items())
ticks = sum(t - before.get(k, (0, 0))[1] for k, (_, t) in after.items())
print(f"{switches / seconds:.0f} {ticks * 1000 / HZ / seconds:.0f} {len(pids)}")

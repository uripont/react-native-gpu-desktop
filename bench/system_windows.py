"""What measure.py needs from Windows: processes and their usage, from the Win32 API."""

import ctypes
import winreg
from ctypes import wintypes

KERNEL = ctypes.WinDLL("kernel32", use_last_error=True)
KERNEL.CreateToolhelp32Snapshot.restype = wintypes.HANDLE
KERNEL.OpenProcess.restype = wintypes.HANDLE
KERNEL.CloseHandle.argtypes = [wintypes.HANDLE]


class ProcessEntry(ctypes.Structure):
    _fields_ = [
        ("size", wintypes.DWORD), ("usage", wintypes.DWORD), ("pid", wintypes.DWORD),
        ("heap", ctypes.c_size_t), ("module", wintypes.DWORD), ("threads", wintypes.DWORD),
        ("parent", wintypes.DWORD), ("priority", wintypes.LONG), ("flags", wintypes.DWORD),
        ("exe", wintypes.WCHAR * 260),
    ]


class MemoryCounters(ctypes.Structure):
    """PROCESS_MEMORY_COUNTERS_EX"""

    _fields_ = [
        ("size", wintypes.DWORD), ("page_faults", wintypes.DWORD),
        *((name, ctypes.c_size_t) for name in (
            "peak_working_set", "working_set", "peak_paged_pool", "paged_pool",
            "peak_nonpaged_pool", "nonpaged_pool", "pagefile", "peak_pagefile", "private_bytes",
        )),
    ]


KERNEL.Process32FirstW.argtypes = KERNEL.Process32NextW.argtypes = [wintypes.HANDLE, ctypes.POINTER(ProcessEntry)]
KERNEL.K32GetProcessMemoryInfo.argtypes = [wintypes.HANDLE, ctypes.POINTER(MemoryCounters), wintypes.DWORD]
KERNEL.GetProcessTimes.argtypes = [wintypes.HANDLE, *[ctypes.POINTER(ctypes.c_uint64)] * 4]
KERNEL.QueryProcessCycleTime.argtypes = [wintypes.HANDLE, ctypes.POINTER(ctypes.c_uint64)]
QUERY_LIMITED_INFORMATION = 0x1000
# The rate of the counter that process cycles are counted with.
with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, r"HARDWARE\DESCRIPTION\System\CentralProcessor\0") as key:
    CYCLES_PER_SECOND = winreg.QueryValueEx(key, "~MHz")[0] * 1e6


def executable(app):
    # Electrobun's folder keeps its launcher in bin/ and has nothing to put at
    # the top: Windows has no shell script that could stand in as Bench.exe.
    for found in (app / "Bench.exe", app / "bin" / "launcher.exe"):
        if found.exists():
            return found
    return app / f"{app.name}.exe"


def helper_pids():
    return set()  # WebView2's processes are children of the app


def activate(_pid):
    return True  # Windows does not let another process ask; a new window opens in front


def in_front(_pid):
    return True


def parents():
    listing = KERNEL.CreateToolhelp32Snapshot(2, 0)
    entry = ProcessEntry(size=ctypes.sizeof(ProcessEntry))
    found = {}
    more = KERNEL.Process32FirstW(listing, ctypes.byref(entry))
    while more:
        found[entry.pid] = entry.parent
        more = KERNEL.Process32NextW(listing, ctypes.byref(entry))
    KERNEL.CloseHandle(listing)
    return found


def usage_of(pid):
    process = KERNEL.OpenProcess(QUERY_LIMITED_INFORMATION, False, pid)
    if not process:
        return None
    created, exited, kernel, user = (ctypes.c_uint64() for _ in range(4))
    cycles = ctypes.c_uint64()
    memory = MemoryCounters(size=ctypes.sizeof(MemoryCounters))
    read = (KERNEL.GetProcessTimes(process, created, exited, kernel, user)
            and KERNEL.QueryProcessCycleTime(process, ctypes.byref(cycles))
            and KERNEL.K32GetProcessMemoryInfo(process, ctypes.byref(memory), memory.size))
    KERNEL.CloseHandle(process)
    # Not the kernel and user times: they charge a whole 15.6 ms tick to whatever
    # runs as it ends, and an app that draws 64 times a second in step with the
    # tick is charged for nearly nothing or for far too much.
    return (created.value, {"cpu": cycles.value / CYCLES_PER_SECOND, "bytes": memory.private_bytes}) if read else None


def snapshot(root, _preexisting):
    known = parents()
    # A parent's id can be reused, so a child must also be younger than it.
    first = usage_of(root)
    if first is None:
        raise RuntimeError(f"Unable to sample PID {root}. Rerun with a stable process tree.")
    tree, usage = [(root, first[0])], {(root, first[0]): first[1]}
    for pid, created in tree:
        for child, parent in known.items():
            if parent != pid or child == pid:
                continue
            row = usage_of(child)
            if row is None:
                raise RuntimeError(f"Unable to sample PID {child}. Rerun with a stable process tree.")
            if row[0] >= created:
                tree.append((child, row[0]))
                usage[child, row[0]] = row[1]
    return usage


def difference(before, after, elapsed):
    spent = sum(row["cpu"] - before[key]["cpu"] for key, row in after.items())
    return {
        "footprint_bytes": sum(row["bytes"] for row in before.values()),
        "cpu_percent_of_one_core": round(spent / elapsed * 100, 2),
    }

"""What measure.py needs from macOS: processes, their usage, and the active app."""

import ctypes
import plistlib
import re
import subprocess


class ResourceUsage(ctypes.Structure):
    """macOS rusage_info_v6, defined in sys/resource.h."""

    _fields_ = [
        ("uuid", ctypes.c_uint8 * 16),
        *((field, ctypes.c_uint64) for field in (
            "user_ticks", "system_ticks", "idle_wakeups", "interrupt_wakeups",
            "pageins", "wired_bytes", "resident_bytes", "footprint_bytes",
            "start_time", "exit_time",
        )),
        # Children's usage, disk, QoS, billing.
        ("_unused", ctypes.c_uint64 * 19),
        *((field, ctypes.c_uint64) for field in ("instructions", "cycles")),
        ("_unused2", ctypes.c_uint64 * 5),
        *((field, ctypes.c_uint64) for field in (
            "performance_user_ticks", "performance_system_ticks",
            "performance_instructions", "performance_cycles", "energy_nj",
        )),
        # Neural engine, page cache, and what a later macOS adds.
        ("_unused3", ctypes.c_uint64 * 32),
    ]


RUSAGE_INFO_V6 = 6


class MachTimebase(ctypes.Structure):
    _fields_ = [("numer", ctypes.c_uint32), ("denom", ctypes.c_uint32)]


def tree(root):
    """The process and its descendants. Electrobun's launcher starts the process that owns the window."""
    children = {}
    for pid, parent, _ in processes():
        children.setdefault(parent, []).append(pid)
    found = [root]
    for pid in found:
        found.extend(children.get(pid, ()))
    return found


# Asked in this process: starting a tool for it, such as osascript, takes longer
# than some of the apps need to start.
ctypes.CDLL("/System/Library/Frameworks/AppKit.framework/AppKit")
OBJC = ctypes.CDLL("/usr/lib/libobjc.A.dylib")
OBJC.objc_getClass.restype = OBJC.sel_registerName.restype = ctypes.c_void_p


def send(target, selector, *args, returns=ctypes.c_void_p, takes=()):
    """An Objective-C message."""
    message = ctypes.CFUNCTYPE(returns, ctypes.c_void_p, ctypes.c_void_p, *takes)(("objc_msgSend", OBJC))
    return message(target, OBJC.sel_registerName(selector), *args)


def activate(pid):
    running = OBJC.objc_getClass(b"NSRunningApplication")
    for each in tree(pid):
        app = send(running, b"runningApplicationWithProcessIdentifier:", each, takes=[ctypes.c_int])
        # Policy 0 is a regular app, one that has windows and a Dock icon.
        if app and send(app, b"activationPolicy", returns=ctypes.c_long) == 0:
            return (send(app, b"isFinishedLaunching", returns=ctypes.c_bool)
                    and send(app, b"activateWithOptions:", 2, returns=ctypes.c_bool, takes=[ctypes.c_ulong]))
    return False


def in_front(pid):
    """Whether the app is the active one: macOS slows down a window that is covered."""
    front = subprocess.run(["lsappinfo", "front"], capture_output=True, text=True).stdout.strip()
    info = subprocess.run(["lsappinfo", "info", "-only", "pid", front], capture_output=True, text=True).stdout
    found = re.search(r"\bpid\W+(\d+)\b", info)
    return found is not None and int(found.group(1)) in tree(pid)


# System services a toolkit starts on the app's behalf. They are children of
# launchd, not of the app, so the process tree alone misses them. WKWebView
# (Tauri, and SwiftUI if it used one) renders in these.
HELPERS = re.compile(r"/XPCServices/com\.apple\.WebKit\.[^/]+\.xpc/")


def processes():
    listing = subprocess.check_output(["ps", "-axo", "pid=,ppid=,comm="], text=True)
    for line in listing.splitlines():
        pid, parent, command = line.split(None, 2)
        yield int(pid), int(parent), command


def helper_pids():
    return {pid for pid, _, command in processes() if HELPERS.search(command)}


LIBSYSTEM = ctypes.CDLL("/usr/lib/libSystem.B.dylib")
LIBSYSTEM.proc_pid_rusage.argtypes = [ctypes.c_int, ctypes.c_int, ctypes.POINTER(ResourceUsage)]
LIBSYSTEM.proc_pid_rusage.restype = ctypes.c_int
TIMEBASE = MachTimebase()
if LIBSYSTEM.mach_timebase_info(ctypes.byref(TIMEBASE)) != 0:
    raise RuntimeError("Unable to read the Mach clock timebase.")


def executable(app):
    with (app / "Contents" / "Info.plist").open("rb") as info:
        return app / "Contents" / "MacOS" / plistlib.load(info)["CFBundleExecutable"]


def snapshot(root, preexisting):
    usage = {}
    for pid in tree(root) + sorted(helper_pids() - preexisting):
        result = ResourceUsage()
        if LIBSYSTEM.proc_pid_rusage(pid, RUSAGE_INFO_V6, ctypes.byref(result)) != 0:
            raise RuntimeError(f"Unable to sample PID {pid}. Rerun with a stable process tree.")
        usage[pid, result.start_time] = result
    return usage


def difference(before, after, elapsed):
    def used(*fields):
        return sum(getattr(row, field) - getattr(before[key], field)
                   for key, row in after.items() for field in fields)

    cpu_ticks = used("user_ticks", "system_ticks")
    cpu_ns = cpu_ticks * TIMEBASE.numer / TIMEBASE.denom
    return {
        "footprint_bytes": sum(row.footprint_bytes for row in before.values()),
        "cpu_percent_of_one_core": round(cpu_ns / (elapsed * 10_000_000), 2),
        # The percentage counts time, and macOS runs light work on slow cores
        # and at low clocks, where it takes longer. These count the work.
        "cycles_per_sec": round(used("cycles") / elapsed),
        "instructions_per_sec": round(used("instructions") / elapsed),
        "cpu_milliwatts": round(used("energy_nj") / elapsed / 1e6, 1),
        "performance_core_percent": round(
            used("performance_user_ticks", "performance_system_ticks") * 100 / max(cpu_ticks, 1)),
        # Idle (package) wakeups alone read 0 on recent Apple Silicon; the
        # interrupt wakeups carry the timer and display-link activity.
        "wakeups_per_sec": round(used("idle_wakeups", "interrupt_wakeups") / elapsed, 1),
    }

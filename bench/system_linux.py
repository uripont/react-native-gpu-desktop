"""What measure.py needs from Linux: processes and their usage, from /proc."""

import json
import os
import subprocess
from pathlib import Path

TICKS = os.sysconf("SC_CLK_TCK")


def executable(app):
    named = app / "Bench"
    return named if named.exists() else app / "bin" / app.name


def sway(*arguments):
    """swaymsg's answer, or None outside a sway session."""
    if not os.environ.get("SWAYSOCK"):
        return None
    return subprocess.run(["swaymsg", *arguments], capture_output=True, text=True, check=True).stdout


def float_windows():
    """A tiling compositor would give a resizable window the whole screen, and
    that host would draw more pixels than the others. Under sway, a benchmark
    window that opens tiled is floated at WORKLOAD.md's 800 x 600. react-native-gpu-desktop names
    its window after the app."""
    sway('for_window [title="^(Bench|react-native-gpu-desktop-.*)$" tiling] "floating enable, border none, resize set 800 600"')


def refresh_rate():
    """The first display's rate, where the compositor says it (sway)."""
    outputs = sway("-t", "get_outputs", "-r")
    modes = [output.get("current_mode") for output in json.loads(outputs or "[]")]
    return next((round(mode["refresh"] / 1000) for mode in modes if mode), None)


def helper_pids():
    return set()  # WebKitGTK's helpers are children of the app


def activate(_pid):
    return True  # Wayland has no way to ask; a new window opens in front


def in_front(_pid):
    return True


def gpu_clients(pid):
    """What each of a process's GPU clients holds in VRAM and GTT, as (total,
    shared) bytes. None where the driver's fdinfo has no such fields."""
    clients = {}
    for info in Path(f"/proc/{pid}/fdinfo").iterdir():
        try:
            text = info.read_text()
        except FileNotFoundError:
            continue  # closed meanwhile
        fields = dict(line.split(":", 1) for line in text.splitlines() if line.startswith("drm-"))
        if "drm-client-id" not in fields:
            continue
        if not {"drm-total-vram", "drm-total-gtt"} <= fields.keys():
            return None
        sizes = {}
        for kind in ("total", "shared"):
            sizes[kind] = 0
            for region in ("vram", "gtt"):
                number, *unit = fields.get(f"drm-{kind}-{region}", "0").split()
                sizes[kind] += int(number) * {"KiB": 2**10, "MiB": 2**20, "GiB": 2**30}[unit[0]] if unit else int(number)
        clients[fields.get("drm-pdev", "").strip(), fields["drm-client-id"].strip()] = sizes["total"], sizes["shared"]
    return clients


def gpu_bytes(processes):
    """The GPU buffers of a process tree, or None where they cannot be read.

    One client can be open in several processes and counts once. A buffer one
    client passes to another is in both their totals. fdinfo says how much of a
    client is shared, but not with whom, so shared memory counts once for the
    tree, at the largest amount one client holds. That can only count too little.
    """
    clients = {}
    for found in processes:
        if found is None:
            return None
        clients.update(found)
    private = sum(total - shared for total, shared in clients.values())
    return private + max((shared for _, shared in clients.values()), default=0)


def snapshot(root, _preexisting):
    stats = {}
    for folder in Path("/proc").iterdir():
        if folder.name.isdigit():
            try:
                # The command, in brackets, can hold spaces; the fields follow it.
                stats[int(folder.name)] = (folder / "stat").read_text().rpartition(")")[2].split()
            except OSError:
                pass  # it exited meanwhile
    tree = [root]
    for pid in tree:
        tree.extend(child for child, fields in stats.items() if int(fields[1]) == pid)
    usage = {}
    for pid in tree:
        try:
            fields = stats[pid]
            rollup = Path(f"/proc/{pid}/smaps_rollup").read_text()
            gpu = gpu_clients(pid)
        except (KeyError, OSError):
            raise RuntimeError(f"Unable to sample PID {pid}. Rerun with a stable process tree.")
        # Pss: memory shared between processes is divided among them. The GPU's
        # buffers are not in it, even where the process has them mapped.
        pss = next(int(line.split()[1]) * 1024 for line in rollup.splitlines() if line.startswith("Pss:"))
        usage[pid, fields[19]] = {"cpu_ticks": int(fields[11]) + int(fields[12]), "bytes": pss, "gpu": gpu}
    return usage


def difference(before, after, elapsed):
    ticks = sum(row["cpu_ticks"] - before[key]["cpu_ticks"] for key, row in after.items())
    process = sum(row["bytes"] for row in before.values())
    gpu = gpu_bytes(row["gpu"] for row in before.values())
    memory = {"footprint_bytes": process, "process_bytes": process}
    if gpu is not None:
        memory |= {"footprint_bytes": process + gpu, "gpu_bytes": gpu}
    return memory | {"cpu_percent_of_one_core": round(ticks / TICKS / elapsed * 100, 2)}

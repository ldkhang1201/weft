import os
import subprocess
import sys
import time

import Quartz


def ghostty_windows():
    infos = Quartz.CGWindowListCopyWindowInfo(Quartz.kCGWindowListOptionOnScreenOnly, Quartz.kCGNullWindowID)
    out = {}
    for w in infos:
        if w.get("kCGWindowOwnerName") == "Ghostty" and w.get("kCGWindowLayer") == 0:
            out[int(w["kCGWindowNumber"])] = int(w["kCGWindowOwnerPID"])
    return out


def main():
    if len(sys.argv) < 4:
        print("usage: termshot.py OUT.png SECONDS COMMAND [ARGS...]")
        return 2
    out, wait, cmd = sys.argv[1], float(sys.argv[2]), sys.argv[3:]
    before = ghostty_windows()
    args = ["open", "-na", "/Applications/Ghostty.app", "--args", "--window-width=120", "--window-height=40", "--confirm-close-surface=false", "-e"] + cmd
    subprocess.run(args, check=True)
    new = {}
    deadline = time.time() + 15
    while time.time() < deadline and not new:
        time.sleep(0.3)
        new = {k: v for k, v in ghostty_windows().items() if k not in before}
    if not new:
        print("no new Ghostty window appeared")
        return 1
    wid, pid = max(new.items())
    time.sleep(wait)
    res = subprocess.run(["screencapture", "-x", "-o", "-l", str(wid), out])
    if pid not in before.values():
        try:
            os.kill(pid, 15)
        except OSError:
            pass
    ok = res.returncode == 0 and os.path.exists(out)
    print("captured" if ok else "capture failed", out, "window", wid)
    return 0 if ok else 1


sys.exit(main())

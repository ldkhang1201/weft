import subprocess, sys, unicodedata, os
K = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "target", "release", "weft")
env = dict(os.environ)
urls = [l.strip() for l in open(sys.argv[1]) if l.strip()]
W = int(sys.argv[2])
def dw(s): return sum(2 if unicodedata.east_asian_width(c) in "WF" else (0 if unicodedata.combining(c) else 1) for c in s)
for u in urls:
    try:
        r = subprocess.run([K, "--dump", "--images", "off", "--width", str(W), u], capture_output=True, text=True, timeout=60, env=env)
    except subprocess.TimeoutExpired:
        print("TIMEOUT", u); continue
    lines = r.stdout.split("\n")
    mx = max((dw(l) for l in lines), default=0)
    over = sum(1 for l in lines if dw(l) > W)
    run = best = 0
    for l in lines:
        run = run + 1 if not l.strip() else 0
        best = max(best, run)
    flag = ("WIDE " if mx > W else "") + ("GAPS " if best > 8 else "") + ("CRASH " if r.returncode else "")
    print(f"{flag:11s} maxw={mx:4d} over={over:4d} gap={best:3d} lines={len(lines):5d} {u}")

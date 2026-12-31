#!/usr/bin/env python3
"""Produce several Clare critical hits in the native game with normal input.

Run from the repository root (needs Xvfb, xdotool and python3):

    cargo build --release --bin claymore
    python3 scripts/crit-playtest.py target/release/claymore

The script starts its own Xvfb display and runs the game in a temporary
directory with scripts/crit-playtest.save.json. Set KEEP_CRIT_RUN=/some/dir
to keep the game log and final save. Each action is written by the game to
its save; the script only reads that copy to decide when to send the next
xdotool event and to count Clare's solid hits (crits). It exits nonzero if
fewer than three crits occur.
"""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parent.parent
# Screen position of the yoma's hex (5, 4) at 1280x800 with the default camera.
TARGET = (674, 435)


def main():
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/claymore").resolve()
    run = Path(tempfile.mkdtemp(prefix="claymore-crit-"))
    env = dict(os.environ)
    env.pop("RUSTFLAGS", None)
    env.setdefault("VK_ICD_FILENAMES", "/usr/share/vulkan/icd.d/lvp_icd.json")
    display = next(n for n in range(90, 300) if not Path(f"/tmp/.X11-unix/X{n}").exists())
    env["DISPLAY"] = f":{display}"
    xvfb = game = None

    def x(*args, check=True):
        return subprocess.run(["xdotool", *map(str, args)], env=env, check=check,
                              stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True).stdout.strip()

    def click(px, py):
        x("mousemove", "--window", wid, px, py)
        time.sleep(0.15)
        x("mousedown", 1)
        time.sleep(0.15)
        x("mouseup", 1)

    def key(k):
        x("keydown", k)
        time.sleep(0.15)
        x("keyup", k)

    save = run / "claymore.save.json"

    def combat():
        for _ in range(20):
            try:
                d = json.loads(save.read_text())
                return d.get("combat")
            except (OSError, ValueError):
                time.sleep(0.05)
        return None

    crits = 0
    attacks = 0
    try:
        (run / "assets").symlink_to(ROOT / "assets", target_is_directory=True)
        shutil.copy(ROOT / "scripts/crit-playtest.save.json", save)
        xvfb = subprocess.Popen(["Xvfb", env["DISPLAY"], "-screen", "0", "1280x800x24", "-nolisten", "tcp"],
                                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        for _ in range(100):
            if Path(f"/tmp/.X11-unix/X{display}").exists():
                break
            time.sleep(0.1)

        with open(run / "game.log", "w") as log:
            game = subprocess.Popen([str(binary)], cwd=run, env=env, stdout=log, stderr=subprocess.STDOUT)
            wid = None
            deadline = time.time() + 120
            while time.time() < deadline:
                if game.poll() is not None:
                    raise RuntimeError("game exited during startup")
                for w in x("search", "--onlyvisible", "--name", "Claymore", check=False).split():
                    if x("getwindowpid", w, check=False) == str(game.pid):
                        wid = w
                if wid:
                    break
                time.sleep(0.2)
            if not wid:
                raise RuntimeError("game window not found")
            x("windowsize", wid, 1280, 800)
            x("windowmove", wid, 0, 0)
            x("windowfocus", wid)
            time.sleep(8)
            click(215, 688)  # Continue
            time.sleep(5)

            last_turn = None
            deadline = time.time() + 180
            while crits < 3 and time.time() < deadline:
                if game.poll() is not None:
                    raise RuntimeError("game exited")
                c = combat()
                if not c or c.get("over") is not None:
                    raise RuntimeError("combat ended before three crits")
                turn = (c["round"], c["turn"])
                if c["order"][c["turn"]] != "clare":
                    time.sleep(0.3)
                    continue
                if turn == last_turn:
                    time.sleep(0.3)
                    continue
                time.sleep(1.0)  # let the camera settle after the enemy turn
                before = c
                key("1")  # Cut
                time.sleep(0.4)
                click(*TARGET)
                changed = False
                for _ in range(12):
                    time.sleep(0.25)
                    c = combat()
                    if not c or (c["round"], c["turn"]) != turn or c["log"] != before["log"]:
                        changed = True
                        break
                if not changed:
                    # Input may arrive while the previous enemy animation ends.
                    continue
                last_turn = turn

                # The combat log keeps its last 48 entries. Find the overlap
                # between the old log and the new one.
                old, new = before["log"], (c["log"] if c else [])
                overlap = 0
                for n in range(min(len(old), len(new)), -1, -1):
                    if old[len(old) - n:] == new[:n]:
                        overlap = n
                        break
                added = new[overlap:]
                for entry in added:
                    if entry["text"].startswith("Clare ") and entry["kind"] in ("solid", "miss", "glance", "blocked"):
                        attacks += 1
                        print(f"round {before['round']}: {entry['kind']}: {entry['text']}", flush=True)
                        if entry["kind"] == "solid":
                            crits += 1
            time.sleep(2)
        print(f"Clare crits: {crits} ({attacks} attacks)", flush=True)
        return 0 if crits >= 3 else 1
    finally:
        for p in (game, xvfb):
            if p is not None and p.poll() is None:
                p.terminate()
                try:
                    p.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    p.kill()
                    p.wait()
        keep = os.environ.get("KEEP_CRIT_RUN")
        if keep:
            Path(keep).mkdir(parents=True, exist_ok=True)
            for name in ("game.log", "claymore.save.json"):
                if (run / name).exists():
                    shutil.copy(run / name, Path(keep) / name)
        if game is None or game.returncode not in (0, -15, None):
            if (run / "game.log").exists():
                print((run / "game.log").read_text(errors="replace")[-2000:], file=sys.stderr)
        shutil.rmtree(run, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())

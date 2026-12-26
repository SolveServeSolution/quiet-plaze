#!/usr/bin/env python3
"""A pasted Google link: the file's card, its preview, back to a link; what the page file holds of each.
FDL_BIN picks the binary (a devtools build), LOOK=dark the look, QUIET_KEEP_TEST_DIRS=1 keeps the
screenshots (a frame's own page is not in them: it is drawn by WebKit, not the window).
The preview asks Google for a public sample sheet; without a network it is an empty frame, and the checks still hold.
"""
import json
import os
from pathlib import Path
import subprocess
from concurrent.futures import ThreadPoolExecutor
from hlib import scratch_dir

here = Path(__file__).resolve().parent
work = scratch_dir("quiet-google-embed-")
URL = "https://docs.google.com/spreadsheets/d/1BxiMVs0XRA5nFMdKvBdBZjgmUUqptlbs74OgvE2upms/edit#gid=0"


def run(name, script):
    out = work / name
    lib = out / "lib"
    (lib / ".quiet").mkdir(parents=True)
    (out / "home").mkdir()
    (lib / ".quiet" / "preferences.json").write_text(json.dumps({"appearance": os.environ.get("LOOK", "light"), "english": True, "language": "en", "seen_version": "9.9.9", "auto_update": False, "quick_hotkey": False}))
    (lib / "Plan.xml").write_text("<title>Plan</title>\n<p></p>\n")
    (out / "url.txt").write_text(URL)
    (out / "s.txt").write_text(f"resize 1300 850\nwait 1500\nrow Plan\nwait 900\nclick 700 230\nwait 300\nclip text {out}/url.txt\nkey cmd-v\nwait 600\n" + script + "\nwait 1500\nshot end\nquit\n")
    binary = os.environ.get("FDL_BIN") or str(here.parent.parent / "target" / "quick" / "quiet_md")
    env = {"HOME": str(out / "home"), "QUIET_MD_HOME": str(lib), "QUIET_MD_FOLDERS": str(out / "folders.json"), "QUIET_MD_SPACES": str(out / "spaces.json"),
           "FDL_SCRIPT": str(out / "s.txt"), "FDL_SHOTS": str(out), "PATH": "/usr/bin:/bin", "FDL_NOBLINK": "1"}
    if "TMPDIR" in os.environ: env["TMPDIR"] = os.environ["TMPDIR"]
    code = subprocess.run(binary, env=env, cwd=out, stdout=open(out / "log", "w"), stderr=subprocess.STDOUT, timeout=60).returncode
    assert code == 0, f"{name}: exit {code}: {(out / 'log').read_text(errors='replace')[-1200:]}"
    return (lib / "Plan.xml").read_text()


with ThreadPoolExecutor(3) as pool:
    card, undone, preview = pool.map(run, ("card", "undo", "preview"), ("", "key cmd-z", "hover 700 230\nwait 300\nclickat emb-preview\nwait 5000"))
assert f'<figure view-type="Card"><a href="{URL}">' in card, card
assert "<figure" not in undone and f'<a href="{URL}">' in undone, undone
assert f'<figure view-type="Preview"><a href="{URL}">' in preview, preview
print("ok", work)

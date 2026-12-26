#!/usr/bin/env python3
"""A CRM & ERP file: made from the New menu, filled with the example, a deal quoted and an invoice paid in
the window; what the file holds after. FDL_BIN picks the binary (a devtools build), LOOK=dark the look,
QUIET_KEEP_TEST_DIRS=1 keeps the screenshots.
"""
import json
import os
from pathlib import Path
import sqlite3
import subprocess
from concurrent.futures import ThreadPoolExecutor
from hlib import scratch_dir

here = Path(__file__).resolve().parent
work = scratch_dir("quiet-business-")
NEW = "resize 1400 900\nmove 900 800\nwait 1500\nrow lib\nwait 700\nanchor create-folder\nwait 400\nshot menu\nrow CRM & ERP\nwait 1200\n"
SAMPLE = NEW + "clickat tb-biz-sample\nwait 900\n"


def run(name, script):
    out = work / name
    lib = out / "lib"
    (lib / ".quiet").mkdir(parents=True)
    (out / "home").mkdir()
    (lib / ".quiet" / "preferences.json").write_text(json.dumps({"appearance": os.environ.get("LOOK", "light"), "english": True, "language": "en", "seen_version": "9.9.9", "auto_update": False, "quick_hotkey": False}))
    (lib / "Plan.xml").write_text("<title>Plan</title>\n<p></p>\n")
    (out / "s.txt").write_text(script + "wait 1500\nshot end\nquit\n")
    binary = os.environ.get("FDL_BIN") or str(here.parent.parent / "target" / "quick" / "quiet_md")
    env = {"HOME": str(out / "home"), "QUIET_MD_HOME": str(lib), "QUIET_MD_FOLDERS": str(out / "folders.json"), "QUIET_MD_SPACES": str(out / "spaces.json"),
           "FDL_SCRIPT": str(out / "s.txt"), "FDL_SHOTS": str(out), "PATH": "/usr/bin:/bin", "FDL_NOBLINK": "1"}
    if "TMPDIR" in os.environ: env["TMPDIR"] = os.environ["TMPDIR"]
    code = subprocess.run(binary, env=env, cwd=out, stdout=open(out / "log", "w"), stderr=subprocess.STDOUT, timeout=60).returncode
    assert code == 0, f"{name}: exit {code}: {(out / 'log').read_text(errors='replace')[-1200:]}"
    return lib


def rows(lib, table):
    db = sqlite3.connect(lib / "CRM & ERP.sqlite")
    db.row_factory = sqlite3.Row
    return [dict(r) for r in db.execute(f'SELECT * FROM "{table}"')]


STEPS = {
    "empty": NEW + "shot empty\n",
    "overview": SAMPLE + "shot overview\nscroll 900 600 900 300\nwait 400\nshot finance\n",
    "undone": SAMPLE + "key cmd-z\nwait 500\n",
    "deals": SAMPLE + "clickat tb-tab:deals\nwait 600\nshot board\nclickat tb-card:Blue Orchid Travel\nwait 500\nshot deal\nclickat tb-act:quote\nwait 700\nclickat tb-act:line\nwait 400\nshot items\nkey escape\n",
    "invoice": SAMPLE + "scroll 900 600 900 300\nwait 400\nclickat tb-act:pay\nwait 700\nshot payment\nclickat tb-go:INV-1\nwait 700\nshot paid\nclickat tb-act:print\nwait 1200\n",
    "companies": SAMPLE + "clickat tb-tab:companies\nwait 500\nshot companies\n",
}
with ThreadPoolExecutor(3) as pool:
    got = dict(zip(STEPS, pool.map(run, STEPS, STEPS.values())))
assert rows(got["empty"], "Deals") == [] and len(rows(got["overview"], "Deals")) == 5
assert rows(got["undone"], "Deals") == [], "one undo takes the example out"
assert len(rows(got["deals"], "Quotations")) == 4, "a quotation from the deal"
assert len(rows(got["invoice"], "Payments")) == 2, "the late invoice paid"
page = next(got["invoice"].glob("**/Invoice INV-1.xml")).read_text()
assert "Riverside Hotel" in page and "฿138,672.00" in page, page
print("ok", work)

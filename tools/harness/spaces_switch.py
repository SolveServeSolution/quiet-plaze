"""Workspaces (docs/design/spaces.md): two top-level folders, Work and Home.

Build with `--features devtools`, then run this file (FDL_BIN selects another build).

  make     one workspace, 个人, shows both folders; ⌘⇧K › New Workspace… makes Office with Work
           in it, which this window goes to: Home's pages are not in its sidebar
  switch   each workspace's tabs come back as they were left, and what is typed just before
           switching is saved
  window   Office in a window of its own: ⌘⇧K shows it is open there; after 退出 both windows
           come back
  link     a link to Home's page followed in Office goes to the workspace holding it
  folder   Work out of 个人 through its menu: it stays in Office, its files untouched
  delete   Office deleted: Work, in no other workspace, leaves the sidebar; its files stay

Each case goes on from what the one before left (folders.json, spaces.json, the libraries).
Everything happens in a temporary folder with a temporary HOME. Screenshots are left there.
"""
import json
import os
from pathlib import Path
import re
import subprocess
from hlib import scratch_dir

here = Path(__file__).resolve().parent
work = scratch_dir("quiet-spaces-")
lib, folders, spaces = work / "lib", work / "folders.json", work / "spaces.json"
PREFS = json.dumps({"appearance": os.environ.get("LOOK", "light"), "english": True, "language": "en", "seen_version": "9.9.9", "auto_update": False, "quick_hotkey": False})
for d, pages in (("Work", ("Alpha", "Beta")), ("Home", ("Gamma",))):
    (lib / d / ".quiet").mkdir(parents=True)
    (lib / d / ".quiet" / "preferences.json").write_text(PREFS)
    for p in pages: (lib / d / f"{p}.md").write_text(f"text of {p}\n")
folders.write_text(json.dumps({"v": 1, "folders": [{"key": "k-work", "path": str(lib / "Work"), "added": 1}, {"key": "k-home", "path": str(lib / "Home"), "added": 2}]}))
(work / "home").mkdir()


def launch(name, script):
    out = work / name
    out.mkdir()
    (out / "s.txt").write_text("resize 1300 850\nwait 2000\nmove 700 500\nwait 500\n" + script + "\n")
    binary = os.environ.get("FDL_BIN") or str(here.parent.parent / "target" / "quick" / "quiet_md")
    env = {"HOME": str(work / "home"), "QUIET_MD_HOME": str(lib / "Work"), "QUIET_MD_FOLDERS": str(folders), "QUIET_MD_SPACES": str(spaces),
           "FDL_SCRIPT": str(out / "s.txt"), "FDL_SHOTS": str(out), "PATH": "/usr/bin:/bin", "FDL_NOBLINK": "1"}
    if "TMPDIR" in os.environ: env["TMPDIR"] = os.environ["TMPDIR"]
    code = subprocess.run(binary, env=env, cwd=out, stdout=open(out / "log", "w"), stderr=subprocess.STDOUT, timeout=120).returncode
    return code, (out / "log").read_text(errors="replace")


def run(name, script):
    """The script, then 退出 (what the window shows is written down)."""
    code, log = launch(name, script + "\nwait 900\nquit")
    assert code == 0, f"{name}: exit {code}: {log[-1200:]}"


def rows(name):
    """The sidebar's rows as Quiet opens again (the step looks for one that is not there, so this ends without 退出)."""
    code, log = launch(name, "hoverrow __rows__")
    seen = re.search(r'titled "__rows__"; shown: (\[.*\])', log)
    assert code == 3 and seen, f"{name}: exit {code}: {log[-1200:]}"
    return json.loads(seen.group(1))


def saved(): return json.loads(spaces.read_text())
def files(): return sorted(str(p.relative_to(lib)) for p in lib.rglob("*.md"))


def make():
    run("one", "shot one\nkey cmd-shift-k\nwait 400\nshot menu-one\nkey escape\nwait 200\nrow Home\nwait 400")
    assert {"Work", "Alpha", "Home"} <= set(rows("one-rows"))
    assert not spaces.exists() or len(saved()["spaces"]) == 1
    run("make", "row Alpha\nwait 600\nkey cmd-shift-k\nwait 400\nrow New Workspace…\nwait 500\ntype Office\nanchor space-folder:Work\nwait 300\nshot dialog\nkey enter\nwait 900\nshot office")
    now = rows("make-rows")
    assert "Work" in now and "Home" not in now and "Gamma" not in now, now
    first, office = saved()["spaces"]
    assert (first["folders"], office["folders"], office["name"]) == (["k-work", "k-home"], ["k-work"], "Office"), saved()


def switch():
    run("switch", "row Beta\nwait 700\nshowing Beta\nkey cmd-shift-k\nwait 400\nshot menu-two\nrow Personal\nwait 900\nshowing Alpha\n"
        "key cmd-t\nwait 500\nrow Home\nwait 500\nrow Gamma\nwait 700\nshowing Gamma\nclick 600 230\nwait 200\ntype TYPED\nkey cmd-shift-k\nwait 400\nrow Office\nwait 900\nshowing Beta\nshot office\n"
        "key cmd-shift-k\nwait 400\nrow Personal\nwait 900\nshowing Gamma\nshot personal")
    assert "TYPED" in (lib / "Home/Gamma.md").read_text(), "typed just before switching"


def window():
    run("window", "windows 1\nkey cmd-shift-k\nwait 400\nanchor space-window:Office\nwait 1500\nwindows 2\nwindow 1\nshowing Beta\nshot office-window")
    assert len(saved()["open"]) == 2, saved()
    run("again", "windows 2\nwait 300\nshot back")
    s = saved()
    s["open"] = []
    spaces.write_text(json.dumps(s))


def link():
    at = saved()["spaces"][0]["tabs"]
    gamma = at["tabs"][at["active"]]["target"]  # Personal was left on it
    run("link", f"key cmd-shift-k\nwait 400\nrow Office\nwait 900\nshowing Beta\nurl quietmd://open?doc={gamma}\nwait 1200\nshowing Gamma\nshot followed")


def folder():
    run("folder", "rrow Work\nwait 400\nshot folder-menu\nrow Workspaces…\nwait 400\nshot folder-spaces\nrow Personal\nwait 700\nshot unchecked\nkey escape\nwait 300")
    now = rows("folder-rows")
    assert "Work" not in now and "Home" in now, now
    assert [s["folders"] for s in saved()["spaces"]] == [["k-home"], ["k-work"]], saved()
    assert len(json.loads(folders.read_text())["folders"]) == 2


def delete():
    before = files()
    run("delete", "key cmd-shift-k\nwait 400\nrow Office\nwait 900\nkey cmd-shift-k\nwait 400\nrow Edit “Office”…\nwait 500\nshot edit\nanchor space-delete\nwait 500\nshot confirm\nkey tab\nkey enter\nwait 1000\nshot deleted")
    now = rows("delete-rows")
    assert "Work" not in now and "Home" in now, now
    assert len(saved()["spaces"]) == 1 and files() == before
    assert [f["key"] for f in json.loads(folders.read_text())["folders"]] == ["k-home"]


print(f"Artifacts: {work}", flush=True)
for case in (make, switch, window, link, folder, delete):
    case()
    print("ok", case.__name__, flush=True)
left = subprocess.run(["pgrep", "-fl", "quiet_md"], capture_output=True, text=True).stdout
assert str(work) not in left, f"still running: {left}"

"""A 数据表's 看板 and 时间线 (src/table/views.rs), from a file of one text column and three rows.

Build with `--features devtools`, then run this file (FDL_BIN selects another build; LOOK=dark).

  board  视图 › 看板视图, 添加状态字段: the three rows under 未分类; A dragged to 进行中, B dropped on A there:
         both take the option, B before A; the file opened again, C dropped on B and taken back whole by one ⌘Z
  line   视图 › 时间线视图, 添加日期字段; 添加记录 starts today; its bar dragged 3 days on, then its end
         2 days further
  grid   back to the 表格 and again to the 看板 by the menu; the file's views are kept, and typing on the
         看板 writes nothing

What the app wrote is read back from the file. QUIET_KEEP_TEST_DIRS=1 keeps the screenshots.
"""
import datetime
import json
import os
from pathlib import Path
import sqlite3
import subprocess
from hlib import scratch_dir

here = Path(__file__).resolve().parent
work = scratch_dir("quiet-table-views-")


def run(name, script, lib=None):
    out = work / name
    out.mkdir()
    # opened before, the folder comes back folded
    unfold = "" if lib is None else "row lib\nwait 700\n"
    if lib is None:
        lib = out / "lib"
        (lib / ".quiet").mkdir(parents=True)
        (lib / ".quiet" / "preferences.json").write_text(json.dumps({"appearance": os.environ.get("LOOK", "light"), "english": True, "language": "en", "seen_version": "9.9.9", "auto_update": False, "quick_hotkey": False}))
        db = sqlite3.connect(lib / "Tasks.sqlite")
        db.executescript("""CREATE TABLE "Tasks" ("Name" TEXT); INSERT INTO "Tasks" VALUES ('A'),('B'),('C');
CREATE TABLE _tables (id INTEGER PRIMARY KEY, name TEXT, position INTEGER, next_auto INTEGER);
CREATE TABLE _fields (id INTEGER PRIMARY KEY, table_id INTEGER, table_name TEXT, name TEXT, position INTEGER, type TEXT, options TEXT, description TEXT);
CREATE TABLE _views (id INTEGER PRIMARY KEY, table_id INTEGER, table_name TEXT, name TEXT, position INTEGER, type TEXT, config TEXT);
CREATE TABLE _meta (key TEXT PRIMARY KEY, value TEXT); INSERT INTO _meta VALUES ('format', '2'), ('app', 'Quiet.md');""")
        db.close()
    (out / "home").mkdir()
    (out / "s.txt").write_text("resize 1300 850\nwait 2000\n" + unfold + "row Tasks\nwait 900\n" + script + "\nwait 900\nshot end\nquit\n")
    binary = os.environ.get("FDL_BIN") or str(here.parent.parent / "target" / "quick" / "quiet_md")
    env = {"HOME": str(out / "home"), "QUIET_MD_HOME": str(lib), "QUIET_MD_FOLDERS": str(out / "folders.json"), "QUIET_MD_SPACES": str(out / "spaces.json"),
           "FDL_SCRIPT": str(out / "s.txt"), "FDL_SHOTS": str(out), "PATH": "/usr/bin:/bin", "FDL_NOBLINK": "1"}
    if "TMPDIR" in os.environ: env["TMPDIR"] = os.environ["TMPDIR"]
    code = subprocess.run(binary, env=env, cwd=out, stdout=open(out / "log", "w"), stderr=subprocess.STDOUT, timeout=90).returncode
    assert code == 0, f"{name}: exit {code}: {(out / 'log').read_text(errors='replace')[-1200:]}"
    return lib


def rows(lib, *cols):
    with sqlite3.connect(lib / "Tasks.sqlite") as c:
        return [tuple(r) for r in c.execute("SELECT %s FROM Tasks ORDER BY _order" % ", ".join(f'"{x}"' for x in cols))]


def views(lib):
    with sqlite3.connect(lib / "Tasks.sqlite") as c: return [r[0] for r in c.execute("SELECT type FROM _views ORDER BY position")]


NEW = "clickat tb-views\nwait 400\nclickat {}\nwait 500\nclickat {}\nwait 600\n"
DRAG = "downat {0}\nwait 100\ndragby 8 0\nwait 100\ndragat {1}\nwait 200\nupat {1}\nwait 500\n"


def board():
    lib = run("board", NEW.format("tb-new-board", "tb-make-status") + "shot made\n" + DRAG.format("tb-card:A", "tb-col:In progress .5 .8") + "downat tb-card:B\nwait 100\ndragby 8 0\nwait 100\ndragat tb-card:A\nwait 200\nshot over\nupat tb-card:A\nwait 600")
    assert rows(lib, "Name", "Status") == [("B", "In progress"), ("A", "In progress"), ("C", None)], rows(lib, "Name", "Status")
    assert views(lib)[-1] == "kanban", views(lib)
    # opened again: the views are kept; C dropped on B takes its option and its place, ⌘Z gives both back at once
    back = run("board-undo", "clickat tb-views\nwait 400\nshot menu\nclickat tb-view:Kanban view\nwait 600\n" + DRAG.format("tb-card:C", "tb-card:B") + "shot three\nkey cmd-z\nwait 500", lib)
    assert rows(back, "Name", "Status") == [("B", "In progress"), ("A", "In progress"), ("C", None)], rows(back, "Name", "Status")


def line():
    lib = run("line", NEW.format("tb-new-line", "tb-make-dates") + "clickat tb-add\nwait 700\nshot added\nkey escape\nwait 400\n"
              "downat tb-bar:Untitled record\nwait 100\ndragby 54 0\nwait 200\nupat tb-bar:Untitled record\nwait 500\nshot moved\n"
              "downat tb-bar:Untitled record .8 .5\nwait 100\ndragby 36 0\nwait 200\nshot stretching\nupat tb-bar:Untitled record .8 .5\nwait 500\nshot stretched")
    today = datetime.date.today()
    want = tuple((today + datetime.timedelta(days=n)).isoformat() for n in (3, 5))
    got = rows(lib, "Start date", "End date")[-1]
    assert got == want, (got, want)


def grid():
    lib = run("grid", NEW.format("tb-new-board", "tb-make-status") + "type xyz\nkey backspace\nkey down\ntype q\nwait 300\nclickat tb-views\nwait 400\nclickat tb-view:Grid view\nwait 600\nshot grid\nclickat tb-views\nwait 400\nclickat tb-view:Kanban view\nwait 500")
    assert rows(lib, "Name") == [("A",), ("B",), ("C",)], rows(lib, "Name")
    assert views(lib) == ["grid", "kanban"], views(lib)


if __name__ == "__main__":
    import concurrent.futures as f
    with f.ThreadPoolExecutor(3) as pool:
        for job in [pool.submit(c) for c in (board, line, grid)]: job.result()
    print("ok", work)

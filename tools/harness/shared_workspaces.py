"""A company's own server (docs/design/cloud-teams.md): two people, two computers, one server.

Needs `npm ci` in cloud/selfhost/docker, and a build with `--features devtools` (FDL_BIN, default target/quick/quiet_md).
The server is cloud/selfhost/worker.js in miniflare on this machine, as docker/serve.mjs runs it, with
Google stood in for (DEV_AUTH: the code `dev:<email>` is that person at corp.test).

  owner    connects with the key, syncs Product and Private, and shares Product with Ann through
           New Shared Workspace…
  member   Ann pastes the server's address, Sign in with Google, picks Team in the workspaces' menu: a workspace
           Team with Product in it comes down; Private is nowhere to be seen
  edit     what Ann adds is the owner's too
  removed  Ann taken out: her sync stops, her files stay
  everyone Team made everyone's: Ann, not added again, is back in it

Everything is in a temporary folder with a temporary HOME; QUIET_KEEP_TEST_DIRS=1 keeps the screenshots.
"""
import json
import os
from pathlib import Path
import re
import shutil
import socket
import subprocess
import time
import urllib.parse
import urllib.request
from hlib import scratch_dir

repo = Path(__file__).resolve().parents[2]
work = scratch_dir("quiet-shared-")
KEY = "qk_a_key_for_this_check_only_0000"
with socket.socket() as s: s.bind(("127.0.0.1", 0)); PORT = s.getsockname()[1]
BASE = f"http://127.0.0.1:{PORT}"
PREFS = json.dumps({"appearance": os.environ.get("LOOK", "light"), "english": True, "language": "en", "seen_version": "9.9.9", "auto_update": False, "quick_hotkey": False})
SERVER = """import { Miniflare } from "miniflare";
const [worker, port, data, key] = process.argv.slice(2);
const mf = new Miniflare({ host: "127.0.0.1", port: +port, cf: false, modules: true, scriptPath: worker, compatibilityDate: "2026-07-01", compatibilityFlags: ["nodejs_compat"],
  bindings: { MODE: "selfhost", SERVER_VERSION: "docker", QUIET_KEY: key, PUBLIC_URL: `http://127.0.0.1:${port}`, GOOGLE_DESKTOP_CLIENT_ID: "test.apps.googleusercontent.com", GOOGLE_DESKTOP_CLIENT_SECRET: "x", GOOGLE_DOMAINS: "corp.test", OWNER_EMAIL: "boss@corp.test", DEV_AUTH: "1", ENVIRONMENT: "dev" },
  d1Databases: { DB: "quiet-sync" }, d1Persist: `${data}/d1`, durableObjectsPersist: `${data}/do`,
  durableObjects: Object.fromEntries(["Library", "Account", "Limiter", "Blobs"].map((c) => [c.toUpperCase(), { className: c, useSQLite: true }])) });
await mf.ready; console.log("up");
process.on("SIGTERM", async () => { await mf.dispose(); process.exit(0); });
"""


def computer(name, folders):
    """A computer's folders, settings and HOME; what the app is run with."""
    d = work / name
    for f, pages in folders.items():
        (d / "docs" / f / ".quiet").mkdir(parents=True)
        (d / "docs" / f / ".quiet" / "preferences.json").write_text(PREFS)
        for p, text in pages.items(): (d / "docs" / f / f"{p}.md").write_text(text)
    (d / "home").mkdir()
    (d / "folders.json").write_text(json.dumps({"v": 1, "folders": [{"key": f"k-{f}", "path": str(d / "docs" / f), "added": i} for i, f in enumerate(folders)]}))
    env = {"HOME": str(d / "home"), "QUIET_MD_HOME": str(d / "docs" / next(iter(folders))), "QUIET_MD_FOLDERS": str(d / "folders.json"), "QUIET_MD_SPACES": str(d / "spaces.json"),
           "QUIET_CLOUD_HOME": str(d / "cloud"), "PATH": "/usr/bin:/bin", "FDL_NOBLINK": "1"}
    if "TMPDIR" in os.environ: env["TMPDIR"] = os.environ["TMPDIR"]
    return d, env


def run(who, name, script, meanwhile=None):
    d, env = who
    out = d / name
    out.mkdir()
    (out / "s.txt").write_text("resize 1300 900\nwait 1500\n" + script + "\nwait 500\nquit\n")
    log = out / "log"
    p = subprocess.Popen(os.environ.get("FDL_BIN") or str(repo / "target/quick/quiet_md"), env=dict(env, FDL_SCRIPT=str(out / "s.txt"), FDL_SHOTS=str(out)), cwd=out, stdout=open(log, "w"), stderr=subprocess.STDOUT)
    try:
        if meanwhile: meanwhile(log)
        code = p.wait(120)
    finally: p.kill()
    text = log.read_text(errors="replace")
    assert code == 0 and "PANIC" not in text, f"{name}: exit {code}: {text[-1500:]}"


def google(email):
    """The browser's part: Google's page, once the app asks for it, answers the app with a code."""
    def answer(log):
        for _ in range(300):
            m = re.search(r"devtools: open (https://accounts\.google\.com\S+)", log.read_text(errors="replace"))
            if m: break
            time.sleep(0.1)
        assert m, "the app opened no Google page: " + log.read_text(errors="replace")[-1500:]
        q = dict(urllib.parse.parse_qsl(urllib.parse.urlsplit(m[1]).query))
        assert q["client_id"] == "test.apps.googleusercontent.com", q
        back = urllib.request.urlopen(q["redirect_uri"] + "?" + urllib.parse.urlencode({"state": q["state"], "code": f"dev:{email}"}), timeout=20)
        assert back.url.startswith(BASE + "/signed-in"), back.url
    return answer


(work / "server.mjs").write_text(SERVER)
shutil.copy(repo / "cloud/selfhost/worker.js", work)  # workerd reads modules under where it runs only
(work / "node_modules").symlink_to(repo / "cloud/selfhost/docker/node_modules")
server = subprocess.Popen(["node", str(work / "server.mjs"), "worker.js", str(PORT), str(work / "data"), KEY], cwd=work, stdout=subprocess.PIPE, stderr=open(work / "server.log", "w"), text=True)
try:
    assert server.stdout.readline().strip() == "up", (work / "server.log").read_text()[-1500:]
    boss = computer("boss", {"Product": {"Plan": "the plan\n"}, "Private": {"Salaries": "not for Ann\n"}})
    ann = computer("ann", {"Mine": {"Diary": "Ann's own\n"}})
    (boss[0] / "link").write_text("quietmd://open?view=sync&connect=" + urllib.parse.quote(f"{BASE}/pair#{KEY}", safe=""))
    sync = "url quietmd://open?view=sync\nwait 1200\n"

    run(boss, "connect", f"url @{boss[0] / 'link'}\nwait 1200\nanchor sync-own-offer-connect\nwait 3000\nshot connected\nanchor sync-button-Product\nwait 500\nanchor sync-button-Private\nwait 5000\nshot synced")
    run(boss, "share", sync + "wait 1500\nanchor shared-new\nwait 600\ntype Team\nanchor shared-folder:Product\nwait 200\nshot everyone\nanchor shared-everyone\nwait 300\nanchor shared-email\nwait 200\ntype eve@elsewhere.test\nkey enter\nwait 300\nshot refused\n"
        "key cmd-a\ntype ann@corp.test\nkey enter\nwait 300\nshot dialog\nanchor shared-save\nwait 2500\nshot shared")
    print("owner ok")

    (ann[0] / "address").write_text(BASE)
    run(ann, "sign-in", sync + f"click 1078 140\nwait 800\nanchor sync-own-entry\nwait 700\nshot own\nanchor sync-own-show-connect\nwait 500\nanchor sync-own-connect-field\nwait 200\ntype @{ann[0] / 'address'}\nkey enter\nwait 2500\nshot address\nanchor sync-own-google\nwait 5000\nshot member", google("ann@corp.test"))
    run(ann, "open", "wait 4000\nkey cmd-shift-k\nwait 500\nshot menu\nrow Team\nwait 6000\nshot opened")
    got = sorted(p.name for p in ann[0].rglob("*.md") if p.is_file())
    assert got == ["Diary.md", "Plan.md"], got
    plan = next(ann[0].rglob("Plan.md"))
    assert plan.read_text() == "the plan\n"
    team = next(s for s in json.loads((ann[0] / "spaces.json").read_text())["spaces"] if s["name"] == "Team")
    keys = {f["key"]: f["path"] for f in json.loads((ann[0] / "folders.json").read_text())["folders"]}
    assert [Path(keys[k]).resolve() for k in team["folders"]] == [plan.parent.resolve()], (team, keys)
    print("member ok")

    plan.with_name("Notes.md").write_text("from Ann\n")
    run(ann, "edit", "wait 6000\nshot edit")
    run(boss, "edit", "wait 6000")
    assert (boss[0] / "docs/Product/Notes.md").read_text() == "from Ann\n"
    print("edit ok")

    run(boss, "remove", sync + "wait 1500\nanchor shared-edit-Team\nwait 600\nanchor shared-remove:ann@corp.test\nwait 300\nanchor shared-save\nwait 2500\nshot removed")
    (boss[0] / "docs/Product/Later.md").write_text("after Ann\n")
    run(boss, "later", "wait 5000")
    run(ann, "removed", sync + "wait 4000\nshot removed")
    assert plan.read_text() == "the plan\n" and not plan.with_name("Later.md").exists()
    print("removed ok")

    run(boss, "everyone", sync + "wait 1500\nanchor shared-edit-Team\nwait 600\nanchor shared-everyone\nwait 300\nanchor shared-save\nwait 2500\nshot shared")
    run(ann, "everyone", "wait 6000\nshot back")
    assert plan.with_name("Later.md").read_text() == "after Ann\n"
    print("everyone ok")
finally:
    server.terminate()
    try: server.wait(20)
    except subprocess.TimeoutExpired: server.kill()

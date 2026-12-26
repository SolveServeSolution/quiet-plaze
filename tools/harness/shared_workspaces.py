"""A company's own server (docs/design/cloud-teams.md): two people, two computers, one server.

Needs `npm ci` in cloud/selfhost/docker, and a build with `--features devtools` (FDL_BIN, default target/quick/quiet_md).
The server is cloud/selfhost/worker.js in miniflare on this machine, as docker/serve.mjs runs it, with
Google stood in for (DEV_AUTH: the code `dev:<email>` is that person at corp.test).

  owner    connects with the key and syncs Product and Plans: both are in the server's one workspace, Team
  member   Ann pastes the server's address, Sign in with Google, picks Team in the workspaces' menu: a workspace
           Team with both in it comes down
  edit     what Ann adds is the owner's too
  later    so is a file of the owner's Ann's
  view     the owner gives Ann Can view on Product (People & access): its pages refuse her typing, a file she adds stays
           on her computer, and the owner's next file still comes
  private  Product for nobody but those given it: Ann's copy stays where it is and stops syncing
  suspend  Ann suspended is signed out, her files kept

Everything is in a temporary folder with a temporary HOME; QUIET_KEEP_TEST_DIRS=1 keeps the screenshots.
"""
import json
import os
from pathlib import Path
import re
import shutil
import socket
import stat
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
  bindings: { MODE: "selfhost", SERVER_VERSION: "docker", QUIET_KEY: key, PUBLIC_URL: `http://127.0.0.1:${port}`, GOOGLE_DESKTOP_CLIENT_ID: "test.apps.googleusercontent.com", GOOGLE_DESKTOP_CLIENT_SECRET: "x", GOOGLE_DOMAINS: "corp.test", OWNER_EMAIL: "boss@corp.test", WORKSPACE_NAME: "Team", DEV_AUTH: "1", ENVIRONMENT: "dev" },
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
    boss = computer("boss", {"Product": {"Plan": "the plan\n"}, "Plans": {"Next": "next year\n"}})
    ann = computer("ann", {"Mine": {"Diary": "Ann's own\n"}})
    (boss[0] / "link").write_text("quietmd://open?view=sync&connect=" + urllib.parse.quote(f"{BASE}/pair#{KEY}", safe=""))
    sync = "url quietmd://open?view=sync\nwait 1200\n"

    run(boss, "connect", f"url @{boss[0] / 'link'}\nwait 1200\nanchor sync-own-offer-connect\nwait 3000\nshot connected\nanchor sync-button-Product\nwait 5000\nshot synced")
    run(boss, "shared", sync + "wait 1500\nanchor sync-button-Plans\nwait 5000\nshot shared")  # (the toast of connecting covered it before)
    print("owner ok")

    (ann[0] / "address").write_text(BASE)
    run(ann, "sign-in", sync + f"click 1078 140\nwait 800\nanchor sync-own-entry\nwait 700\nshot own\nanchor sync-own-show-connect\nwait 500\nanchor sync-own-connect-field\nwait 200\ntype @{ann[0] / 'address'}\nkey enter\nwait 2500\nshot address\nanchor sync-own-google\nwait 5000\nshot member", google("ann@corp.test"))
    run(ann, "open", "wait 4000\nkey cmd-shift-k\nwait 500\nshot menu\nrow Team\nwait 6000\nshot opened")
    got = sorted(p.name for p in ann[0].rglob("*.md") if p.is_file())
    assert got == ["Diary.md", "Next.md", "Plan.md"], got
    plan = next(ann[0].rglob("Plan.md"))
    assert plan.read_text() == "the plan\n"
    team = next(s for s in json.loads((ann[0] / "spaces.json").read_text())["spaces"] if s["name"] == "Team")
    keys = {f["key"]: f["path"] for f in json.loads((ann[0] / "folders.json").read_text())["folders"]}
    assert {Path(keys[k]).resolve() for k in team["folders"]} == {plan.parent.resolve(), next(ann[0].rglob("Next.md")).parent.resolve()}, (team, keys)
    print("member ok")

    plan.with_name("Notes.md").write_text("from Ann\n")
    run(ann, "edit", "wait 6000\nshot edit")
    run(boss, "edit", "wait 6000")
    assert (boss[0] / "docs/Product/Notes.md").read_text() == "from Ann\n"
    print("edit ok")

    (boss[0] / "docs/Product/Later.md").write_text("from the owner\n")
    run(boss, "later", "wait 5000")
    run(ann, "later", "wait 6000\nshot later")
    assert plan.with_name("Later.md").read_text() == "from the owner\n"
    print("later ok")

    def api(method, path, body=None, token=None):
        r = urllib.request.Request(BASE + path, None if body is None else json.dumps(body).encode(), {"Quiet-Protocol": "1", "Content-Type": "application/json", **({"Authorization": f"Bearer {token}"} if token else {})}, method=method)
        return json.load(urllib.request.urlopen(r, timeout=20))
    key = api("POST", "/v1/auth/pair", {"secret": KEY, "device_id": "id-check", "device_name": "check", "platform": "macos"})["token"]
    product = next(l["id"] for l in api("GET", "/v1/libraries", token=key)["libraries"] if l["name"] == "Product")
    head = lambda: api("GET", f"/v1/libraries/{product}/head", token=key)
    run(boss, "access", f"resize 1300 1300\n{sync}wait 1500\nanchor sync-go-people\nwait 600\nshot people\nanchor access-{product}\nwait 1500\nshot access\nanchor access-ann@corp.test\nwait 500\nshot menu\nrow Can view\nwait 2000\nmove 5 1200\nwait 300\nshot given")
    assert api("GET", f"/v1/libraries/{product}/access", token=key) == {"everyone": "edit", "people": [{"email": "ann@corp.test", "level": "view"}]}
    run(ann, "told", "wait 5000")
    was = head()
    plan.with_name("Sneak.md").write_text("Ann's, not to go up\n")
    run(ann, "view", "wait 5000\nrow Plan\nwait 900\nclick 800 500\ntype x\nwait 600\nshot refused\nwait 3000")
    assert plan.read_text() == "the plan\n" and head() == was, (plan.read_text(), was, head())
    assert plan.stat().st_flags & stat.UF_IMMUTABLE, "the files a viewer has are marked as locked ones are"
    (boss[0] / "docs/Product/Last.md").write_text("still comes\n")
    (boss[0] / "docs/Product/Later.md").write_text("changed by the owner\n")
    run(boss, "view", "wait 6000")
    assert not (boss[0] / "docs/Product/Sneak.md").exists()
    run(ann, "last", "wait 6000")
    assert plan.with_name("Last.md").read_text() == "still comes\n" and plan.with_name("Later.md").read_text() == "changed by the owner\n" and plan.with_name("Sneak.md").exists()
    print("view ok")

    api("PATCH", f"/v1/libraries/{product}/access", {"everyone": "none", "people": {"ann@corp.test": None}}, key)
    run(ann, "private", f"wait 5000\n{sync}wait 1000\nshot private")
    assert plan.read_text() == "the plan\n" and not plan.stat().st_flags & stat.UF_IMMUTABLE
    print("private ok")

    api("PUT", "/v1/workspaces/w_company/members/ann%40corp.test", {"role": "suspended"}, key)
    run(ann, "suspended", f"wait 5000\n{sync}wait 1000\nshot suspended")
    assert plan.read_text() == "the plan\n"
    print("suspend ok")
finally:
    server.terminate()
    try: server.wait(20)
    except subprocess.TimeoutExpired: server.kill()

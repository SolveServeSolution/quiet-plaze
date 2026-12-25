// People on a self-hosted server (docs/design/cloud-teams.md). Its owner (the key, or OWNER_EMAIL with
// Google) has every folder and shares some of them as workspaces; anyone at the company's Google domain
// may sign in, and reaches the folders of the workspaces their address is on or that are everyone's, nothing else. A member's
// session never enters `route`: `memberRoute` names what it may do, and all the rest is refused.
//
// shortcut: files are kept by their hash under the one owner, so a member who already knows the hash of a
// file in a folder not shared with them could read it, or ask if it is there; keep each workspace's files
// apart (an Account per workspace) if a server is ever shared by people who mustn't learn even that.

import { P, type ChangeWorkspace, type Me, type NewLibrary, type NewWorkspace, type ServerInfo, type SignedIn, type Workspace } from "../../shared/api";
import { authenticate, signInTeam, signInsOf, type Who } from "./auth";
import type { Env } from "./env";
import { body, fail, json, newId, now } from "./http";
import * as ops from "./ops";
import { OWNER, owner, quota } from "./selfhost";

const list = (s?: string) => (s ?? "").split(",").map((d) => d.trim().toLowerCase().replace(/^@/, "")).filter(Boolean);
const address = (s: unknown) => typeof s === "string" ? s.trim().toLowerCase() : "";

/** For `/v1/status`: how to sign in with Google here; nothing when it isn't set up. */
export function googleOf(env: Env): Pick<ServerInfo, "google"> {
  const domains = list(env.GOOGLE_DOMAINS), client_id = (env.GOOGLE_DESKTOP_CLIENT_SECRET && env.GOOGLE_DESKTOP_CLIENT_ID) || "";
  const web_client_id = (env.PUBLIC_URL && env.GOOGLE_WEB_CLIENT_SECRET && env.GOOGLE_WEB_CLIENT_ID) || undefined;
  return (client_id || web_client_id) && domains.length ? { google: { client_id, web_client_id, domains } } : {};
}

/** `POST /v1/auth/google`: someone at the company's domain, by Google's own word for it (`hd`): anyone may make a plain Google account with a company address. */
export async function signIn(env: Env, req: Request): Promise<SignedIn> {
  const g = googleOf(env).google;
  if (!g) return fail("not_found", "this server has no Google sign-in: connect with its key (POST /v1/auth/pair)");
  env.GOOGLE_CLIENT_IDS = [g.client_id, g.web_client_id].filter(Boolean).join(",");
  const admin = await owner(env);
  return signInTeam(env, req, (id) => {
    if (!id.hd || !g.domains.includes(id.hd.toLowerCase())) return fail("forbidden", `only Google accounts of ${g.domains.join(", ")} may sign in here`);
    return address(env.OWNER_EMAIL) && address(id.email) === address(env.OWNER_EMAIL) ? { ...admin, picture: null } : null;
  });
}

// ---- workspaces ----

/** The workspaces a member (bound: their address) is in: those they were added to, and everyone's. */
const MINE = "(SELECT workspace_id FROM workspace_members WHERE email = ? UNION SELECT id FROM workspaces WHERE everyone = 1)";

/** The company's own workspace (WORKSPACE_NAME); its id is the apps' to know too (`api::COMPANY`). */
const COMPANY = "w_company";
const companyName = (env: Env) => (env.WORKSPACE_NAME ?? "").trim().slice(0, 100);
/** It is there, by the name set, and everyone's; without the setting, one made earlier is like any other. */
async function company(env: Env) {
  const name = companyName(env), t = now();
  if (name) await env.DB.prepare("INSERT INTO workspaces (id, name, everyone, created_at, updated_at) VALUES (?, ?, 1, ?, ?) ON CONFLICT(id) DO UPDATE SET name = excluded.name, everyone = 1, updated_at = excluded.updated_at WHERE name != excluded.name OR everyone != 1").bind(COMPANY, name, t, t).run();
}

/** Folders a workspace holds at most. */
const FOLDERS = 200;
/** A new folder may be made in workspace `id`: it is there (a member, `email`, is in it) and has room. */
export async function roomIn(env: Env, id: unknown, email: string | null) {
  const found = typeof id === "string" && await env.DB.prepare(`SELECT (SELECT COUNT(*) FROM libraries WHERE workspace_id = w.id AND deleted_at IS NULL) AS n FROM workspaces w WHERE id = ?${email === null ? "" : ` AND id IN ${MINE}`}`).bind(id, ...(email === null ? [] : [email])).first<{ n: number }>();
  if (!found) return fail("not_found", "no such workspace");
  if (found.n >= FOLDERS) fail("bad_request", `a workspace has at most ${FOLDERS} folders`);
}

/** The workspaces, with their folders and people: all of them, or those `email` is in. */
async function workspaces(env: Env, email: string | null): Promise<Workspace[]> {
  await company(env);
  const mine = email === null ? "" : ` WHERE id IN ${MINE}`, arg = email === null ? [] : [email];
  const [ws, libs, people] = await env.DB.batch<any>([
    env.DB.prepare(`SELECT id, name, everyone FROM workspaces${mine} ORDER BY id != '${COMPANY}', created_at`).bind(...arg),
    env.DB.prepare("SELECT id, workspace_id FROM libraries WHERE workspace_id IS NOT NULL AND deleted_at IS NULL ORDER BY created_at"),
    env.DB.prepare("SELECT m.workspace_id, m.email, (SELECT u.name FROM users u WHERE lower(u.email) = m.email AND u.deleted_at IS NULL ORDER BY u.created_at DESC LIMIT 1) AS name FROM workspace_members m ORDER BY m.added_at, m.email"),
  ]);
  return ws.results.map((w) => ({
    id: w.id, name: w.name, role: email === null ? "owner" : "member", everyone: !!w.everyone,
    libraries: libs.results.filter((l) => l.workspace_id === w.id).map((l) => l.id),
    members: people.results.filter((m) => m.workspace_id === w.id).map((m) => ({ email: m.email, name: m.name ?? null })),
  }));
}

/** Members' open live feeds end: each comes back, and is let in only where it still belongs. */
async function recheck(env: Env) {
  const rows = (await env.DB.prepare("SELECT token_hash FROM sessions WHERE user_id != ? AND revoked_at IS NULL").bind(OWNER).all<{ token_hash: string }>()).results;
  if (rows.length) await ops.closeFeeds(env, OWNER, rows.map((r) => ops.sessionId(r.token_hash)));
}

const nameOf = (n: unknown) => { const s = typeof n === "string" ? n.trim().slice(0, 100) : ""; return s || fail("bad_request", "name"); };

async function change(env: Env, id: string, b: ChangeWorkspace) {
  const t = now(), todo = [env.DB.prepare("UPDATE workspaces SET updated_at = ? WHERE id = ?").bind(t, id)];
  if (b.name !== undefined) todo.push(env.DB.prepare("UPDATE workspaces SET name = ? WHERE id = ?").bind(nameOf(b.name), id));
  if (b.everyone !== undefined) {
    if (typeof b.everyone !== "boolean") fail("bad_request", "everyone");
    todo.push(env.DB.prepare("UPDATE workspaces SET everyone = ? WHERE id = ?").bind(b.everyone ? 1 : 0, id));
  }
  if (b.libraries !== undefined) {
    const ids = [...new Set(b.libraries)];
    if (!Array.isArray(b.libraries) || ids.length > FOLDERS || !ids.every((l) => /^l_[a-z2-7]{10,40}$/.test(l))) fail("bad_request", "libraries");
    todo.push(env.DB.prepare("UPDATE libraries SET workspace_id = NULL WHERE workspace_id = ?").bind(id));
    for (const l of ids) todo.push(env.DB.prepare("UPDATE libraries SET workspace_id = ? WHERE id = ? AND user_id = ? AND deleted_at IS NULL").bind(id, l, OWNER));
  }
  if (b.members !== undefined) {
    if (!Array.isArray(b.members)) fail("bad_request", "members");
    const domains = list(env.GOOGLE_DOMAINS), who = [...new Set(b.members.map(address))];
    if (who.length > 500) fail("bad_request", "a workspace has at most 500 people");
    for (const e of who) if (e.length > 254 || !/^[^@\s]+@[^@\s]+$/.test(e) || !domains.includes(e.split("@")[1])) fail("bad_request", `${e || "an empty address"} can't sign in here: only Google accounts of ${domains.join(", ") || "a domain set in GOOGLE_DOMAINS"} can`);
    // Who stays keeps the day they were added.
    todo.push(env.DB.prepare("DELETE FROM workspace_members WHERE workspace_id = ? AND email NOT IN (SELECT value FROM json_each(?))").bind(id, JSON.stringify(who)));
    for (const e of who) todo.push(env.DB.prepare("INSERT OR IGNORE INTO workspace_members (workspace_id, email, added_at) VALUES (?, ?, ?)").bind(id, e, t));
  }
  todo.push(env.DB.prepare("INSERT INTO audit (user_id, kind, detail, time) VALUES (?, 'workspace', ?, ?)").bind(OWNER, `${id} ${Object.keys(b).join(" ")}`.slice(0, 200), t));
  await env.DB.batch(todo);
  if (b.libraries !== undefined || b.members !== undefined || b.everyone !== undefined) await recheck(env);
}

/** `/v1/workspaces…` from the server's owner. */
export async function ownerRoute(req: Request, env: Env, parts: string[]): Promise<Response> {
  const m = req.method, id = parts[2];
  if (!id) {
    if (m === "GET") return json({ workspaces: await workspaces(env, null) });
    if (m !== "POST") return fail("not_found", "no such route");
    const name = nameOf((await body<NewWorkspace>(req))?.name), made = newId("w_"), t = now();
    await env.DB.prepare("INSERT INTO workspaces (id, name, created_at, updated_at) VALUES (?, ?, ?, ?)").bind(made, name, t, t).run();
    return json((await workspaces(env, null)).find((w) => w.id === made), 201);
  }
  if (parts.length !== 3 || !(await env.DB.prepare("SELECT 1 FROM workspaces WHERE id = ?").bind(id).first())) return fail("not_found", "no such workspace");
  if (m === "PATCH") { await change(env, id, (await body<ChangeWorkspace>(req)) ?? {}); return json((await workspaces(env, null)).find((w) => w.id === id)); }
  if (m === "DELETE") {
    if (id === COMPANY && companyName(env)) fail("bad_request", "this is the company's workspace: take WORKSPACE_NAME out of the server's settings first");
    await env.DB.batch([
      env.DB.prepare("UPDATE libraries SET workspace_id = NULL WHERE workspace_id = ?").bind(id),
      env.DB.prepare("DELETE FROM workspace_members WHERE workspace_id = ?").bind(id),
      env.DB.prepare("DELETE FROM workspaces WHERE id = ?").bind(id),
      env.DB.prepare("INSERT INTO audit (user_id, kind, detail, time) VALUES (?, 'workspace', ?, ?)").bind(OWNER, `${id} deleted`, now()),
    ]);
    await recheck(env);
    return json({});
  }
  return fail("not_found", "no such route");
}

// ---- what a member may ask ----

// Refused as `owner_only`, not `forbidden`: the app takes the latter for a session that ended, and signs out.

/** On a shared folder: read it, write its files, follow it. Renaming, deleting, clearing its history and its keys are the owner's. */
const IN_LIBRARY = new Set(["GET ", "GET head", "POST head", "POST commit", "POST changes", "POST restore", "GET log", "POST history", "GET live"]);

export interface Routes {
  create(who: Who, b: NewLibrary): Promise<Response>;
  library(who: Who, id: string, rest: string[]): Promise<Response>;
  objects(who: Who, parts: string[]): Promise<Response>;
}

export async function memberRoute(req: Request, env: Env, who: Who, parts: string[], to: Routes): Promise<Response> {
  const m = req.method, path = parts.slice(1).join("/");
  if (!(await env.ACCOUNT.get(env.ACCOUNT.idFromName(who.user)).take("requests", 1, P.requests_per_minute, 60_000))) fail("rate_limited", "too many requests", { retry_after: 10 });
  const u = await env.DB.prepare("SELECT id, email, name, picture FROM users WHERE id = ?").bind(who.user).first<any>();
  const email = address(u?.email);
  if (m === "POST" && path === "auth/logout") { await ops.revokeSessions(env, who.user, ops.sessionId(who.session)); return json({}); }
  if (m === "GET" && path === "sessions") return json({ sessions: await ops.sessionsOf(env, who.user, who.session) });
  if (m === "DELETE" && parts[1] === "sessions" && parts.length <= 3 && !new URL(req.url).search) return json(await ops.revokeSessions(env, who.user, parts[2] ?? null, who.session));
  // The files are the owner's, and so is the space they take.
  if (m === "GET" && path === "me") return json({ user: { id: u.id, email: u.email, name: u.name, picture: u.picture ?? null, plan: "member" }, usage: { current: 0, history: 0, quota: quota(env) }, limits: { max_file_bytes: P.max_file_bytes, max_files_per_library: P.max_files_per_library, upload_bytes_per_hour: P.upload_bytes_per_hour }, sign_ins: await signInsOf(env, who.user) } satisfies Me);
  if (m === "GET" && path === "workspaces") return json({ workspaces: await workspaces(env, email) });
  const shared = `user_id = ? AND deleted_at IS NULL AND workspace_id IN ${MINE}`;
  if (m === "GET" && path === "libraries") {
    if (new URL(req.url).searchParams.get("deleted") === "1") return json({ libraries: [] });
    return json({ libraries: (await env.DB.prepare(`SELECT * FROM libraries WHERE ${shared} ORDER BY created_at`).bind(OWNER, email).all<any>()).results.map(ops.library) });
  }
  // A folder of their own is made in a workspace they are in, and is the owner's like the rest there.
  if (m === "POST" && path === "libraries") {
    const b = (await body<NewLibrary>(req)) ?? {};
    if (b.workspace === undefined) fail("owner_only", "only the server's owner can make a folder outside a shared workspace");
    await roomIn(env, b.workspace, email);
    return to.create({ ...who, user: OWNER }, b);
  }
  if (parts[1] === "libraries" && parts[2]) {
    if (!(await env.DB.prepare(`SELECT 1 FROM libraries WHERE id = ? AND ${shared}`).bind(parts[2], OWNER, email).first())) fail("not_found", "no such library");
    if (!IN_LIBRARY.has(`${m} ${parts.slice(3).join("/")}`)) fail("owner_only", "only the server's owner can do that to a shared folder");
    return to.library({ ...who, user: OWNER }, parts[2], parts.slice(3));
  }
  // Files go up before the commit that names them, and come down by their hash: only for someone with a folder here.
  if (parts[1] === "objects") {
    if (!(await env.DB.prepare(`SELECT 1 FROM libraries WHERE ${shared} LIMIT 1`).bind(OWNER, email).first())) fail("owner_only", "nothing is shared with you here");
    return to.objects({ ...who, user: OWNER }, parts);
  }
  return fail("owner_only", "only the server's owner can do that");
}

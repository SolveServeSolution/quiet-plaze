// People on a self-hosted server (docs/design/cloud-teams.md): one workspace for the whole server, like Outline.
// Its owner (the key, or OWNER_EMAIL with Google) and anyone at the company's Google domain (`GOOGLE_DOMAINS`)
// sign in to that one workspace, see and edit all its collections, and can make new ones; renaming, deleting and
// managing the server itself stay the owner's. A member's session never enters `route`: `memberRoute` names what
// it may do, and all the rest is refused.

import { P, type ChangeWorkspace, type Me, type NewLibrary, type ServerInfo, type SignedIn, type Workspace } from "../../shared/api";
import { signInTeam, signInsOf, type Who } from "./auth";
import type { Env } from "./env";
import { body, fail, json, now } from "./http";
import * as ops from "./ops";
import { OWNER, owner, quota } from "./selfhost";

const list = (s?: string) => (s ?? "").split(",").map((d) => d.trim().toLowerCase().replace(/^@/, "")).filter(Boolean);
const address = (s: unknown) => typeof s === "string" ? s.trim().toLowerCase() : "";

/** The server's one workspace (`api::COMPANY`). */
export const COMPANY = "w_company";
const companyName = (env: Env) => (env.WORKSPACE_NAME ?? "").trim().slice(0, 100);

/** For `/v1/status`: how to sign in with Google here; nothing when it isn't set up. */
export function googleOf(env: Env): Pick<ServerInfo, "google"> {
  const domains = list(env.GOOGLE_DOMAINS), client_id = (env.GOOGLE_DESKTOP_CLIENT_SECRET && env.GOOGLE_DESKTOP_CLIENT_ID) || "";
  const web_client_id = (env.PUBLIC_URL && env.GOOGLE_WEB_CLIENT_SECRET && env.GOOGLE_WEB_CLIENT_ID) || undefined;
  return (client_id || web_client_id) && domains.length ? { google: { client_id, web_client_id, domains } } : {};
}

/** Whether this server has a shared team workspace (`WORKSPACE_NAME` or Google sign-in). */
export const hasTeam = (env: Env): boolean => Boolean(companyName(env) || googleOf(env).google);

/** What the server's one workspace is called: `WORKSPACE_NAME`, else a name saved in D1, else the company domain. */
export async function workspaceName(env: Env): Promise<string | undefined> {
  const fixed = companyName(env);
  if (fixed) return fixed;
  const g = googleOf(env).google;
  if (!g) return undefined;
  const row = await env.DB.prepare("SELECT name FROM workspaces ORDER BY id != ?, created_at LIMIT 1").bind(COMPANY).first<{ name: string }>()
    .catch((e) => { if (/no such table/i.test(String(e))) return null; throw e; });
  return row?.name?.trim() || g.domains[0];
}

/** `POST /v1/auth/google`: someone at the company's domain, by Google's own word for it (`hd`): anyone may make a plain Google account with a company address. */
export async function signIn(env: Env, req: Request): Promise<SignedIn> {
  const g = googleOf(env).google;
  if (!g) return fail("not_found", "this server has no Google sign-in: connect with its key (POST /v1/auth/pair)");
  env.GOOGLE_CLIENT_IDS = [g.client_id, g.web_client_id].filter(Boolean).join(",");
  const admin = await owner(env);
  const r = await signInTeam(env, req, (id) => {
    if (!id.hd || !g.domains.includes(id.hd.toLowerCase())) return fail("forbidden", `only Google accounts of ${g.domains.join(", ")} may sign in here`);
    return address(env.OWNER_EMAIL) && address(id.email) === address(env.OWNER_EMAIL) ? { ...admin, email: id.email, name: id.name || admin.name, picture: id.picture } : null;
  });
  // The one account is this person's: their devices say so, those connected with the key too.
  if (r.user.id === OWNER) await env.DB.prepare("UPDATE users SET email = ?, name = ?, picture = ? WHERE id = ?").bind(r.user.email, r.user.name, r.user.picture, OWNER).run();
  return r;
}

// ---- the one workspace ----

/** Collections a workspace holds at most. */
const FOLDERS = 200;

/** Checks that another collection fits in the server's workspace. */
export async function room(env: Env) {
  const r = await env.DB.prepare("SELECT COUNT(*) AS n FROM libraries WHERE user_id = ? AND deleted_at IS NULL").bind(OWNER).first<{ n: number }>();
  if ((r?.n ?? 0) >= FOLDERS) fail("bad_request", `a workspace has at most ${FOLDERS} folders`);
}

/** The server's single workspace (every collection, everyone who signed in); empty on a personal key-only server. */
async function workspaces(env: Env, role: "owner" | "member"): Promise<Workspace[]> {
  const name = await workspaceName(env);
  if (!name) return [];
  const t = now();
  await env.DB.prepare("INSERT INTO workspaces (id, name, everyone, created_at, updated_at) VALUES (?, ?, 1, ?, ?) ON CONFLICT(id) DO UPDATE SET name = excluded.name, everyone = 1, updated_at = excluded.updated_at WHERE name != excluded.name OR everyone != 1").bind(COMPANY, name, t, t).run();
  const [libs, people] = await env.DB.batch<any>([
    env.DB.prepare("SELECT id FROM libraries WHERE user_id = ? AND deleted_at IS NULL AND enc = 'none' ORDER BY created_at").bind(OWNER),
    env.DB.prepare("SELECT lower(email) AS email, name FROM users WHERE id != ? AND lower(email) != ? AND deleted_at IS NULL AND email != '' ORDER BY created_at").bind(OWNER, address(env.OWNER_EMAIL)),
  ]);
  return [{
    id: COMPANY, name, role, everyone: true,
    libraries: libs.results.map((l) => l.id),
    members: people.results.map((m) => ({ email: m.email, name: m.name ?? null })),
  }];
}

const nameOf = (n: unknown) => { const s = typeof n === "string" ? n.trim().slice(0, 100) : ""; return s || fail("bad_request", "name"); };

/** `/v1/workspaces…` from the server's owner: one workspace only, never added or deleted. */
export async function ownerRoute(req: Request, env: Env, parts: string[]): Promise<Response> {
  const m = req.method, id = parts[2];
  if (!id) {
    if (m === "GET") return json({ workspaces: await workspaces(env, "owner") });
    if (m === "POST") fail("bad_request", "this server has one workspace");
    return fail("not_found", "no such route");
  }
  if (parts.length !== 3 || id !== COMPANY || !hasTeam(env)) return fail("not_found", "no such workspace");
  if (m === "PATCH") {
    const b = (await body<ChangeWorkspace>(req)) ?? {};
    if (b.name !== undefined) {
      const next = nameOf(b.name), t = now();
      if (!companyName(env)) await env.DB.prepare("INSERT INTO workspaces (id, name, everyone, created_at, updated_at) VALUES (?, ?, 1, ?, ?) ON CONFLICT(id) DO UPDATE SET name = excluded.name, everyone = 1, updated_at = excluded.updated_at").bind(COMPANY, next, t, t).run();
    }
    return json((await workspaces(env, "owner"))[0]);
  }
  if (m === "DELETE") fail("bad_request", "this server has one workspace");
  return fail("not_found", "no such route");
}

// ---- what a member may ask ----

// Refused as `owner_only`, not `forbidden`: the app takes the latter for a session that ended, and signs out.

/** On a collection: read it, write its files, follow it. Renaming, deleting, clearing its history and its keys are the owner's. */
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
  if (m === "POST" && path === "auth/logout") { await ops.revokeSessions(env, who.user, ops.sessionId(who.session), null, OWNER); return json({}); }
  if (m === "GET" && path === "sessions") return json({ sessions: await ops.sessionsOf(env, who.user, who.session) });
  if (m === "DELETE" && parts[1] === "sessions" && parts.length <= 3 && !new URL(req.url).search) return json(await ops.revokeSessions(env, who.user, parts[2] ?? null, who.session, OWNER));
  // The files are the owner's, and so is the space they take.
  if (m === "GET" && path === "me") return json({ user: { id: u.id, email: u.email, name: u.name, picture: u.picture ?? null, plan: "member" }, usage: { current: 0, history: 0, quota: quota(env) }, limits: { max_file_bytes: P.max_file_bytes, max_files_per_library: P.max_files_per_library, upload_bytes_per_hour: P.upload_bytes_per_hour }, sign_ins: await signInsOf(env, who.user) } satisfies Me);
  if (m === "GET" && path === "workspaces") return json({ workspaces: await workspaces(env, "member") });
  const shared = "user_id = ? AND deleted_at IS NULL AND enc = 'none'";
  if (m === "GET" && path === "libraries") {
    if (new URL(req.url).searchParams.get("deleted") === "1") return json({ libraries: [] });
    return json({ libraries: (await env.DB.prepare(`SELECT * FROM libraries WHERE ${shared} ORDER BY created_at`).bind(OWNER).all<any>()).results.map((r) => ops.library(r, COMPANY)) });
  }
  // Any member may make a collection in the one workspace; it is the owner's like the rest there.
  if (m === "POST" && path === "libraries") {
    const b = (await body<NewLibrary>(req)) ?? {};
    if (b.enc !== undefined && b.enc !== "none") fail("bad_request", "a shared folder isn't end-to-end encrypted");
    if (b.workspace !== undefined && b.workspace !== COMPANY) fail("not_found", "no such workspace");
    await room(env);
    return to.create({ ...who, user: OWNER }, { ...b, workspace: COMPANY });
  }
  if (parts[1] === "libraries" && parts[2]) {
    if (!(await env.DB.prepare(`SELECT 1 FROM libraries WHERE id = ? AND ${shared}`).bind(parts[2], OWNER).first())) fail("not_found", "no such library");
    if (!IN_LIBRARY.has(`${m} ${parts.slice(3).join("/")}`)) fail("owner_only", "only the server's owner can do that to a shared folder");
    return to.library({ ...who, user: OWNER }, parts[2], parts.slice(3));
  }
  if (parts[1] === "objects") return to.objects({ ...who, user: OWNER }, parts);
  return fail("owner_only", "only the server's owner can do that");
}

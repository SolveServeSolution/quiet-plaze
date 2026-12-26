// People on a self-hosted server (docs/design/cloud-teams.md): one workspace for the whole server, like Outline.
// Its owner (the key, or OWNER_EMAIL with Google) and anyone at the company's Google domain (`GOOGLE_DOMAINS`)
// sign in to that one workspace. What each may do goes by their role there (admin, member, viewer, suspended) and
// by each collection's access; managing the server itself stays the owner's. A member's session never enters
// `route`: `memberRoute` names what it may do, and all the rest is refused.

import { P, type ChangeAccess, type ChangeRole, type ChangeWorkspace, type Level, type Library, type LibraryAccess, type Me, type NewLibrary, type Role, type ServerInfo, type SignedIn, type Workspace } from "../../shared/api";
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
  const r = await signInTeam(env, req, async (id) => {
    if (!id.hd || !g.domains.includes(id.hd.toLowerCase())) return fail("forbidden", `only Google accounts of ${g.domains.join(", ")} may sign in here`);
    if (address(env.OWNER_EMAIL) && address(id.email) === address(env.OWNER_EMAIL)) return { ...admin, email: id.email, name: id.name || admin.name, picture: id.picture };
    await renamed(env, id.subject, address(id.email));
    if ((await roleOf(env, address(id.email))) === "suspended") return fail("forbidden", "an admin has suspended this account here");
    return null;
  });
  // The one account is this person's: their devices say so, those connected with the key too.
  if (r.user.id === OWNER) await env.DB.prepare("UPDATE users SET email = ?, name = ?, picture = ? WHERE id = ?").bind(r.user.email, r.user.name, r.user.picture, OWNER).run();
  return r;
}

// ---- roles and access ----

const ROLES = ["admin", "member", "viewer", "suspended"], LEVELS = ["view", "edit", "manage"], EVERYONE = ["edit", "view", "none"];

async function roleOf(env: Env, email: string): Promise<Role> {
  const r = await env.DB.prepare("SELECT role FROM workspace_members WHERE workspace_id = ? AND email = ?").bind(COMPANY, email).first<{ role: Role }>();
  return r?.role ?? "member";
}

/** Google gave the person another address since they were last here: their role and access go along, a suspension too. */
async function renamed(env: Env, subject: string, email: string) {
  const was = address((await env.DB.prepare("SELECT u.email FROM identities i JOIN users u ON u.id = i.user_id WHERE i.provider = 'google' AND i.subject = ?").bind(subject).first<{ email: string }>())?.email);
  if (!was || was === email) return;
  await env.DB.batch([
    env.DB.prepare("UPDATE OR REPLACE workspace_members SET email = ? WHERE email = ?").bind(email, was),
    env.DB.prepare("UPDATE OR REPLACE library_access SET email = ? WHERE email = ?").bind(email, was),
  ]);
}

/** What `role` may do in collection `r` (its `access`, and `level`: the person's own there); null: it isn't there for them. */
function levelOf(role: Role, r: { access: LibraryAccess["everyone"]; level?: Level | null }): Level | null {
  if (role === "admin" || role === "owner") return "manage";
  const l = r.level ?? (r.access === "none" ? null : r.access);
  return role === "viewer" ? l && "view" : role === "member" ? l : null;
}

/** The collections there for `email`, each with what they may do in it. */
async function visible(env: Env, role: Role, email: string, id?: string): Promise<{ row: any; level: Level }[]> {
  const rows = await env.DB.prepare(`SELECT l.*, a.level FROM libraries l LEFT JOIN library_access a ON a.library_id = l.id AND a.email = ? WHERE l.user_id = ? AND l.deleted_at IS NULL AND l.enc = 'none'${id ? " AND l.id = ?" : ""} ORDER BY l.created_at`).bind(email, OWNER, ...(id ? [id] : [])).all<any>();
  return rows.results.flatMap((row) => { const level = levelOf(role, row); return level ? [{ row, level }] : []; });
}
const shown = ({ row, level }: { row: any; level: Level }): Library => ({ ...ops.library(row, COMPANY), access: level });

const emailOf = (s: string) => { let e = ""; try { e = address(decodeURIComponent(s)); } catch { /* not one */ } return e.length <= 254 && /^[^@\s]+@[^@\s]+$/.test(e) ? e : fail("bad_request", "email"); };
const audit = (env: Env, who: Who, kind: string, detail: string) => env.DB.prepare("INSERT INTO audit (user_id, kind, detail, time) VALUES (?, ?, ?, ?)").bind(who.user, kind, detail.slice(0, 500), now());

/** `PUT /v1/workspaces/w_company/members/:email`, by the owner or an admin (`email`: theirs). */
async function changeRole(req: Request, env: Env, who: Who, role: Role, email: string, target: string): Promise<Response> {
  const next = (await body<ChangeRole>(req))?.role;
  if (!ROLES.includes(next)) fail("bad_request", "role");
  if (target === address(env.OWNER_EMAIL)) fail("bad_request", "the owner's role can't be changed");
  if (role !== "owner" && target === email) fail("bad_request", "another admin changes your role");
  const t = now();
  await workspaces(env, role, email);
  await env.DB.batch([
    // A member is what everyone is: no row.
    next === "member" ? env.DB.prepare("DELETE FROM workspace_members WHERE workspace_id = ? AND email = ?").bind(COMPANY, target)
      : env.DB.prepare("INSERT INTO workspace_members (workspace_id, email, role, added_at) VALUES (?, ?, ?, ?) ON CONFLICT(workspace_id, email) DO UPDATE SET role = excluded.role").bind(COMPANY, target, next, t),
    audit(env, who, "role", `${next} ${target}`),
  ]);
  const users = (await env.DB.prepare("SELECT id FROM users WHERE lower(email) = ? AND id != ?").bind(target, OWNER).all<{ id: string }>()).results;
  for (const u of users) {
    if (next === "suspended") await ops.revokeSessions(env, u.id, null, null, OWNER);
    else await ops.closeFeeds(env, OWNER, (await ops.sessionsOf(env, u.id, "")).map((s) => s.id));
  }
  return json((await workspaces(env, role, email))[0]);
}

/** `/v1/libraries/:id/access`, by someone who manages it. */
async function access(req: Request, env: Env, who: Who, id: string): Promise<Response> {
  if (req.method === "PATCH") {
    const b = (await body<ChangeAccess>(req)) ?? {}, people = Object.entries(b.people ?? {}).map(([e, level]) => [emailOf(encodeURIComponent(e)), level] as const);
    if (b.everyone !== undefined && !EVERYONE.includes(b.everyone) || people.length > 200 || people.some(([, l]) => l !== null && !LEVELS.includes(l))) fail("bad_request", "everyone and people");
    await env.DB.batch([
      ...(b.everyone !== undefined ? [env.DB.prepare("UPDATE libraries SET access = ? WHERE id = ?").bind(b.everyone, id)] : []),
      ...people.map(([e, level]) => level === null ? env.DB.prepare("DELETE FROM library_access WHERE library_id = ? AND email = ?").bind(id, e)
        : env.DB.prepare("INSERT INTO library_access (library_id, email, level) VALUES (?, ?, ?) ON CONFLICT(library_id, email) DO UPDATE SET level = excluded.level").bind(id, e, level)),
      audit(env, who, "library_access", `${id} ${JSON.stringify(b)}`),
    ]);
    await env.LIBRARY.get(env.LIBRARY.idFromName(id)).accessChanged();
  } else if (req.method !== "GET") return fail("not_found", "no such route");
  const [lib, people] = await env.DB.batch<any>([
    env.DB.prepare("SELECT access FROM libraries WHERE id = ?").bind(id),
    env.DB.prepare("SELECT email, level FROM library_access WHERE library_id = ? ORDER BY email").bind(id),
  ]);
  return json({ everyone: lib.results[0].access, people: people.results } satisfies LibraryAccess);
}

// ---- the one workspace ----

/** Collections a workspace holds at most. */
const FOLDERS = 200;

/** Checks that another collection fits in the server's workspace. */
export async function room(env: Env) {
  const r = await env.DB.prepare("SELECT COUNT(*) AS n FROM libraries WHERE user_id = ? AND deleted_at IS NULL").bind(OWNER).first<{ n: number }>();
  if ((r?.n ?? 0) >= FOLDERS) fail("bad_request", `a workspace has at most ${FOLDERS} folders`);
}

/** The server's single workspace, as `email` may see it; empty on a personal key-only server. */
async function workspaces(env: Env, role: Role, email = ""): Promise<Workspace[]> {
  const name = await workspaceName(env);
  if (!name) return [];
  const t = now();
  await env.DB.prepare("INSERT INTO workspaces (id, name, everyone, created_at, updated_at) VALUES (?, ?, 1, ?, ?) ON CONFLICT(id) DO UPDATE SET name = excluded.name, everyone = 1, updated_at = excluded.updated_at WHERE name != excluded.name OR everyone != 1").bind(COMPANY, name, t, t).run();
  const [people, seats] = await env.DB.batch<any>([
    env.DB.prepare("SELECT lower(email) AS email, name, picture FROM users WHERE id != ? AND lower(email) != ? AND deleted_at IS NULL AND email != '' ORDER BY created_at").bind(OWNER, address(env.OWNER_EMAIL)),
    env.DB.prepare("SELECT email, role FROM workspace_members WHERE workspace_id = ? AND email != ? ORDER BY added_at").bind(COMPANY, address(env.OWNER_EMAIL)),
  ]);
  const roles = new Map<string, Role>(seats.results.map((r) => [r.email, r.role]));
  const members = people.results.map((m) => ({ email: m.email as string, name: (m.name ?? null) as string | null, picture: (m.picture ?? null) as string | null, role: roles.get(m.email) ?? "member" as Role }));
  // Given a role before they first signed in; that and who is suspended is for those who manage people.
  const manages = role === "owner" || role === "admin", here = new Set(members.map((m) => m.email));
  if (manages) for (const [e, r] of roles) if (r !== "member" && !here.has(e)) members.push({ email: e, name: null, picture: null, role: r });
  return [{
    id: COMPANY, name, role, everyone: true,
    libraries: (await visible(env, role, email)).map((l) => l.row.id),
    members: members.filter((m) => manages || m.role !== "suspended"),
  }];
}

const nameOf = (n: unknown) => { const s = typeof n === "string" ? n.trim().slice(0, 100) : ""; return s || fail("bad_request", "name"); };

/** `/v1/workspaces…` and a collection's access from the server's owner: one workspace only, never added or deleted. */
export async function ownerRoute(req: Request, env: Env, who: Who, parts: string[]): Promise<Response> {
  const m = req.method, id = parts[2];
  if (parts[1] === "libraries") {
    if (parts.length !== 4 || !hasTeam(env) || !(await visible(env, "owner", "", id)).length) return fail("not_found", "no such library");
    return access(req, env, who, id);
  }
  if (!id) {
    if (m === "GET") return json({ workspaces: await workspaces(env, "owner") });
    if (m === "POST") fail("bad_request", "this server has one workspace");
    return fail("not_found", "no such route");
  }
  if (id !== COMPANY || !hasTeam(env)) return fail("not_found", "no such workspace");
  if (m === "PUT" && parts[3] === "members" && parts.length === 5) return changeRole(req, env, who, "owner", "", emailOf(parts[4]));
  if (parts.length !== 3) return fail("not_found", "no such route");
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

/** On a collection, by what the person may do there. Clearing its history and its keys are the owner's. */
const READS = ["GET ", "GET head", "POST changes", "GET log", "POST history", "GET live"], WRITES = ["POST head", "POST commit", "POST restore"];
const MAY: Record<Level, Set<string>> = { view: new Set(READS), edit: new Set([...READS, ...WRITES]), manage: new Set([...READS, ...WRITES, "PATCH "]) };

export interface Routes {
  create(who: Who, b: NewLibrary): Promise<Response>;
  library(who: Who, id: string, rest: string[]): Promise<Response>;
  objects(who: Who, parts: string[]): Promise<Response>;
}

export async function memberRoute(req: Request, env: Env, who: Who, parts: string[], to: Routes): Promise<Response> {
  const m = req.method, path = parts.slice(1).join("/");
  if (!(await env.ACCOUNT.get(env.ACCOUNT.idFromName(who.user)).take("requests", 1, P.requests_per_minute, 60_000))) fail("rate_limited", "too many requests", { retry_after: 10 });
  const u = await env.DB.prepare("SELECT id, email, name, picture FROM users WHERE id = ?").bind(who.user).first<any>();
  const email = address(u?.email), role = await roleOf(env, email);
  if (role === "suspended") fail("unauthorized", "an admin has suspended this account here");
  if (m === "POST" && path === "auth/logout") { await ops.revokeSessions(env, who.user, ops.sessionId(who.session), null, OWNER); return json({}); }
  if (m === "GET" && path === "sessions") return json({ sessions: await ops.sessionsOf(env, who.user, who.session) });
  if (m === "DELETE" && parts[1] === "sessions" && parts.length <= 3 && !new URL(req.url).search) return json(await ops.revokeSessions(env, who.user, parts[2] ?? null, who.session, OWNER));
  // The files are the owner's, and so is the space they take.
  if (m === "GET" && path === "me") return json({ user: { id: u.id, email: u.email, name: u.name, picture: u.picture ?? null, plan: "member" }, usage: { current: 0, history: 0, quota: quota(env) }, limits: { max_file_bytes: P.max_file_bytes, max_files_per_library: P.max_files_per_library, upload_bytes_per_hour: P.upload_bytes_per_hour }, sign_ins: await signInsOf(env, who.user) } satisfies Me);
  if (m === "GET" && path === "workspaces") return json({ workspaces: await workspaces(env, role, email) });
  if (m === "PUT" && role === "admin" && parts[1] === "workspaces" && parts[2] === COMPANY && parts[3] === "members" && parts.length === 5) return changeRole(req, env, who, role, email, emailOf(parts[4]));
  if (m === "GET" && path === "libraries") {
    if (new URL(req.url).searchParams.get("deleted") === "1") return json({ libraries: role === "admin" ? (await ops.deletedLibraries(env, OWNER)).filter((l) => !l.enc) : [] });
    return json({ libraries: (await visible(env, role, email)).map(shown) });
  }
  // Any member may make a collection in the one workspace; it is the owner's like the rest there, and theirs to manage.
  if (m === "POST" && path === "libraries") {
    if (role === "viewer") fail("owner_only", "a viewer can't make collections");
    const b = (await body<NewLibrary>(req)) ?? {};
    if (b.enc !== undefined && b.enc !== "none") fail("bad_request", "a shared folder isn't end-to-end encrypted");
    if (b.workspace !== undefined && b.workspace !== COMPANY) fail("not_found", "no such workspace");
    await room(env);
    const made = (await (await to.create({ ...who, user: OWNER }, { ...b, workspace: COMPANY })).json()) as Library;
    await env.DB.prepare("INSERT INTO library_access (library_id, email, level) VALUES (?, ?, 'manage')").bind(made.id, email).run();
    return json({ ...made, access: "manage" } satisfies Library, 201);
  }
  if (parts[1] === "libraries" && parts[2]) {
    const id = parts[2], rest = parts.slice(3).join("/");
    if (role === "admin" && m === "POST" && rest === "undelete" && await env.DB.prepare("SELECT 1 FROM libraries WHERE id = ? AND user_id = ? AND enc = 'none'").bind(id, OWNER).first()) return json(await ops.undeleteLibrary(env, OWNER, id));
    const [lib] = await visible(env, role, email, id);
    if (!lib) return fail("not_found", "no such library");
    if (rest === "access" && lib.level === "manage") return access(req, env, who, id);
    if (!MAY[lib.level].has(`${m} ${rest}`) && !(role === "admin" && m === "DELETE" && !rest)) fail("owner_only", lib.level === "view" ? "you can only view this collection" : "only those who manage this collection can do that");
    return m === "GET" && !rest ? json(shown(lib)) : to.library({ ...who, user: OWNER }, id, parts.slice(3));
  }
  // shortcut: contents go by their hash, whichever collection holds them: someone let go of one can still fetch a
  // version whose id they kept, never find a new one; keep objects apart by collection if that ever matters.
  if (parts[1] === "objects") {
    if (role === "viewer" && (m === "PUT" || parts[2] === "upload")) fail("owner_only", "a viewer can't change files");
    return to.objects({ ...who, user: OWNER }, parts);
  }
  return fail("owner_only", "only the server's owner can do that");
}

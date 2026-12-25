// People on a self-hosted server (docs/design/cloud-teams.md): who may sign in with Google, what a
// member reaches (the shared folders' files, and only those), and that taking someone or a folder out
// ends it at once, an open live feed included.
import { SELF } from "cloudflare:test";
import { beforeAll, describe, expect, it } from "vitest";
import { SignJWT, createLocalJWKSet, exportJWK, generateKeyPair } from "jose";
import api from "../api/src/index";
import { standInGoogle } from "../api/src/auth";
import { P, type Libraries, type Library, type Me, type SignedIn, type Status, type Workspace, type Workspaces } from "../shared/api";
import { BASE, E, DAY, call, commit, enc, inDO, libraryStub, move, newLibrary, put } from "./helpers";

const KEY = "qk_test_key_for_the_tests_only_000000";
const body = async <T>(r: Promise<Response>) => (await (await r).json()) as T;
const google = (code: string, device = "d") => call(null, "POST", "/v1/auth/google", { code, code_verifier: "v", redirect_uri: "http://127.0.0.1:1", nonce: "n", device_id: `id-${device}`, device_name: device, platform: "macos" });
async function person(email: string): Promise<string> {
  const r = await google(`dev:${email}`, email);
  expect(r.status).toBe(200);
  return ((await r.json()) as SignedIn).token;
}
const status = async (r: Promise<Response>) => (await r).status;

let boss: string;
beforeAll(async () => { boss = (await body<SignedIn>(call(null, "POST", "/v1/auth/pair", { secret: KEY, device_id: "id-mac", device_name: "mac", platform: "macos" }))).token; });

async function shared(name: string, libraries: string[], members: string[]): Promise<Workspace> {
  const w = await body<Workspace>(call(boss, "POST", "/v1/workspaces", { name }));
  const r = await call(boss, "PATCH", `/v1/workspaces/${w.id}`, { libraries, members });
  expect(r.status).toBe(200);
  return r.json() as Promise<Workspace>;
}

describe("signing in with Google", () => {
  it("says it can, and lets in the company's accounts only", async () => {
    expect((await body<Status>(call(null, "GET", "/v1/status"))).server?.google).toEqual({ client_id: "test.apps.googleusercontent.com", domains: ["corp.test"] });
    expect(await status(google("dev:x@elsewhere.test"))).toBe(403);
    expect(await status(google("dev:x@corp.test.elsewhere.test"))).toBe(403);
    // An id token handed over as one, not by the code this server trades, is not taken.
    expect(await status(call(null, "POST", "/v1/auth/google", { id_token: "dev:a@corp.test", device_id: "d", device_name: "d", platform: "macos" }))).toBe(400);
    const me = await body<Me>(call(await person("ann@corp.test"), "GET", "/v1/me"));
    expect(me.user).toMatchObject({ email: "ann@corp.test", plan: "member" });
    expect(me.user.id).not.toBe("u_owner");
    // The owner's address is the owner, as the key is.
    expect((await body<Me>(call(await person("boss@corp.test"), "GET", "/v1/me"))).user.id).toBe("u_owner");
  });

  it("goes by the domain that manages the account, not by its address", async () => {
    const pair = await generateKeyPair("RS256", { extractable: true });
    const token = (claims: object) => new SignJWT({ email_verified: true, nonce: "n", ...claims }).setProtectedHeader({ alg: "RS256", kid: "k" }).setIssuer("https://accounts.google.com").setAudience("test.apps.googleusercontent.com").setIssuedAt().setExpirationTime("5m").sign(pair.privateKey as CryptoKey);
    let next = "";
    standInGoogle(createLocalJWKSet({ keys: [{ ...(await exportJWK(pair.publicKey)), kid: "k", alg: "RS256" }] }), async () => new Response(JSON.stringify({ id_token: next }), { headers: { "Content-Type": "application/json" } }));
    try {
      // A plain Google account made with a company address (a leaver's, say): Google verified the address, and no company manages it.
      next = await token({ sub: "1", email: "boss@corp.test" });
      expect(await status(google("real"))).toBe(403);
      next = await token({ sub: "2", email: "eve@elsewhere.test", hd: "elsewhere.test" });
      expect(await status(google("real"))).toBe(403);
      next = await token({ sub: "3", email: "zoe@corp.test", hd: "corp.test" });
      expect(await status(google("real"))).toBe(200);
    } finally { standInGoogle(null, null); }
  });

  it("trades a code from its own site with the web client, and from no other address", async () => {
    const pair = await generateKeyPair("RS256", { extractable: true }), WEB = "web.apps.googleusercontent.com";
    const sent: URLSearchParams[] = [];
    standInGoogle(createLocalJWKSet({ keys: [{ ...(await exportJWK(pair.publicKey)), kid: "k", alg: "RS256" }] }), async (_, init) => {
      sent.push(new URLSearchParams(String(init?.body)));
      const id_token = await new SignJWT({ sub: "web-1", email: "wes@corp.test", hd: "corp.test", email_verified: true, nonce: "n" }).setProtectedHeader({ alg: "RS256", kid: "k" }).setIssuer("https://accounts.google.com").setAudience(WEB).setIssuedAt().setExpirationTime("5m").sign(pair.privateKey);
      return Response.json({ id_token });
    });
    const env = { ...E, PUBLIC_URL: "https://notes.corp.test", GOOGLE_WEB_CLIENT_ID: WEB, GOOGLE_WEB_CLIENT_SECRET: "web-secret" };
    const from = (redirect_uri: string, over = {}) => api.fetch(new Request("https://notes.corp.test/v1/auth/google", { method: "POST", headers: { "Quiet-Protocol": String(P.protocol), "Content-Type": "application/json", Origin: "https://notes.corp.test" },
      body: JSON.stringify({ code: "real", code_verifier: "v", redirect_uri, nonce: "n", device_id: "web", device_name: "Brave", platform: "web" }) }), { ...env, ...over } as any, { waitUntil() {}, passThroughOnException() {}, props: {} } as any);
    try {
      expect((await from("https://notes.corp.test/")).status).toBe(200);
      expect(Object.fromEntries(sent[0])).toMatchObject({ client_id: WEB, client_secret: "web-secret", redirect_uri: "https://notes.corp.test/" });
      for (const other of ["https://evil.test/", "https://notes.corp.test/x", "https://notes.corp.test.evil.test/"]) expect((await from(other)).status).toBe(400);
      expect((await from("https://notes.corp.test/", { GOOGLE_WEB_CLIENT_SECRET: undefined })).status).toBe(400);
      expect(sent.length).toBe(1);
    } finally { standInGoogle(null, null); }
  });

  it("asks a member to sign in again after 30 days", async () => {
    const t = await person("old@corp.test");
    await E.DB.prepare("UPDATE sessions SET created_at = created_at - ? WHERE user_id = (SELECT id FROM users WHERE email = 'old@corp.test')").bind(31 * DAY).run();
    expect(await status(call(t, "GET", "/v1/me"))).toBe(401);
  });
});

describe("a shared workspace", () => {
  it("is what a member sees, reads and writes, and nothing beside it", async () => {
    const [lib, secret] = [await newLibrary(boss, "Work"), await newLibrary(boss, "Diary")];
    const first = await commit(boss, { "a.md": "one\n" }, null);
    await move(boss, lib, null, first);
    await move(boss, secret, null, await commit(boss, { "d.md": "mine\n" }, null));
    // Added before she ever signed in, the address as she'd never type it.
    const w = await shared("Office", [lib], [" Bea@Corp.test "]);
    expect(w).toMatchObject({ name: "Office", role: "owner", libraries: [lib], members: [{ email: "bea@corp.test", name: null }] });
    const [bea, cal] = [await person("bea@corp.test"), await person("cal@corp.test")];

    expect((await body<Libraries>(call(bea, "GET", "/v1/libraries"))).libraries).toMatchObject([{ id: lib, workspace: w.id }]);
    expect((await body<Libraries>(call(boss, "GET", "/v1/libraries"))).libraries.find((l) => l.id === secret)!.workspace).toBeUndefined();
    expect((await body<Workspaces>(call(bea, "GET", "/v1/workspaces"))).workspaces).toMatchObject([{ id: w.id, role: "member", members: [{ email: "bea@corp.test", name: "bea" }] }]);
    const second = await commit(bea, { "a.md": "two\n" }, first);
    expect((await move(bea, lib, first, second)).seq).toBe(2);
    expect(await body(call(boss, "GET", `/v1/libraries/${lib}/head`))).toMatchObject({ commit: second });
    expect(await status(call(bea, "GET", `/v1/libraries/${lib}/log`))).toBe(200);

    // Not shared, or no member: as if it weren't there.
    for (const [who, id] of [[bea, secret], [cal, lib], [cal, secret]]) for (const [m, path] of [["GET", ""], ["GET", "/head"], ["GET", "/log"], ["POST", "/changes"], ["DELETE", ""]]) expect(await status(call(who, m, `/v1/libraries/${id}${path}`, m === "POST" ? { from: null } : undefined))).toBe(404);
    expect((await body<Libraries>(call(cal, "GET", "/v1/libraries"))).libraries).toEqual([]);
    expect((await body<Workspaces>(call(cal, "GET", "/v1/workspaces"))).workspaces).toEqual([]);
    expect(await status(call(cal, "GET", `/v1/objects/${first}`))).toBe(403);
    expect(await status(call(cal, "POST", "/v1/objects/missing", { shas: [first] }))).toBe(403);
  });

  it("for everyone is in front of whoever signs in, nobody added, until it no longer is", async () => {
    const [lib, secret] = [await newLibrary(boss, "Handbook"), await newLibrary(boss, "Payroll")];
    const w = await shared("Company", [lib], []);
    const gus = await person("gus@corp.test");
    const sees = async () => (await body<Libraries>(call(gus, "GET", "/v1/libraries"))).libraries.map((l) => l.id);
    expect(w.everyone).toBe(false);
    expect(await sees()).toEqual([]);
    expect(await status(call(boss, "PATCH", `/v1/workspaces/${w.id}`, { everyone: "yes" }))).toBe(400);
    expect(await status(call(gus, "PATCH", `/v1/workspaces/${w.id}`, { everyone: true }))).toBe(403);
    expect(await body(call(boss, "PATCH", `/v1/workspaces/${w.id}`, { everyone: true }))).toMatchObject({ everyone: true, members: [] });
    // Already signed in, or only from now on; writing too, and nothing beside it.
    const hal = await person("hal@corp.test");
    for (const who of [gus, hal]) {
      expect((await body<Libraries>(call(who, "GET", "/v1/libraries"))).libraries.map((l) => l.id)).toEqual([lib]);
      expect((await body<Workspaces>(call(who, "GET", "/v1/workspaces"))).workspaces).toMatchObject([{ id: w.id, role: "member", everyone: true }]);
      expect(await status(call(who, "GET", `/v1/libraries/${secret}`))).toBe(404);
    }
    const first = await commit(hal, { "a.md": "one\n" }, null);
    expect((await move(hal, lib, null, first)).seq).toBe(1);
    // Other changes leave it as it is.
    expect(await body(call(boss, "PATCH", `/v1/workspaces/${w.id}`, { name: "All of us" }))).toMatchObject({ everyone: true });
    expect(await status(call(boss, "PATCH", `/v1/workspaces/${w.id}`, { everyone: false }))).toBe(200);
    expect(await sees()).toEqual([]);
    expect(await status(call(hal, "GET", `/v1/libraries/${lib}/head`))).toBe(404);
  });

  it("makes the company's workspace by itself, everyone's, where members make folders", async () => {
    const ina = await person("ina@corp.test");
    const E2 = { ...E, WORKSPACE_NAME: " Corp Inc " } as any;
    const ask = (who: string, m: string, path: string, b?: unknown) => api.fetch(new Request(`${BASE}${path}`, { method: m, headers: { "Quiet-Protocol": String(P.protocol), "Content-Type": "application/json", Authorization: `Bearer ${who}` }, body: b === undefined ? undefined : JSON.stringify(b) }), E2, { waitUntil() {}, passThroughOnException() {} } as any) as Promise<Response>;
    const mine = async (who: string) => (await body<Workspaces>(ask(who, "GET", "/v1/workspaces"))).workspaces;
    expect(await mine(ina)).toMatchObject([{ id: "w_company", name: "Corp Inc", role: "member", everyone: true, libraries: [] }]);
    const made = await body<Library>(ask(ina, "POST", "/v1/libraries", { name: "Ideas", format: 6, workspace: "w_company" }));
    expect((await mine(ina))[0].libraries).toEqual([made.id]);
    expect((await body<Libraries>(ask(boss, "GET", "/v1/libraries"))).libraries.map((l) => l.id)).toContain(made.id);
    const joe = await person("joe@corp.test");
    expect((await move(joe, made.id, null, await commit(joe, { "a.md": "hi\n" }, null))).seq).toBe(1);
    // Not in a workspace they aren't in, nor one that isn't there; not deleted by them either.
    const closed = await shared("Closed", [], []);
    for (const workspace of [closed.id, "w_none", 5]) expect([workspace, await status(ask(ina, "POST", "/v1/libraries", { name: "x", format: 6, workspace }))]).toEqual([workspace, 404]);
    expect(await status(ask(ina, "DELETE", `/v1/libraries/${made.id}`))).toBe(403);
    // It stays the company's: by its name, everyone's, never ended, and what the owner keeps apart stays apart.
    const own = await newLibrary(boss, "Apart");
    await ask(boss, "PATCH", "/v1/workspaces/w_company", { name: "Other", everyone: false });
    expect(await status(ask(boss, "DELETE", "/v1/workspaces/w_company"))).toBe(400);
    expect((await mine(ina))[0]).toMatchObject({ name: "Corp Inc", everyone: true, libraries: [made.id] });
    expect(await status(ask(ina, "GET", `/v1/libraries/${own}/head`))).toBe(404);
    // Without the setting it is a workspace like any other, and ends like one.
    expect(await status(call(boss, "DELETE", "/v1/workspaces/w_company"))).toBe(200);
  });

  it("leaves everything else to the owner", async () => {
    const lib = await newLibrary(boss, "Own");
    const w = await shared("Rules", [lib], ["dan@corp.test"]);
    const dan = await person("dan@corp.test");
    // Not `forbidden`, which the app takes for a session that ended.
    expect(await body(call(dan, "POST", "/v1/libraries", { name: "x", format: 6 }))).toMatchObject({ error: { code: "owner_only" } });
    for (const [m, path, b] of [
      ["PATCH", `/v1/libraries/${lib}`, { name: "x" }], ["DELETE", `/v1/libraries/${lib}`], ["POST", `/v1/libraries/${lib}/history/clear`, {}], ["POST", `/v1/libraries/${lib}/purge`], ["POST", `/v1/libraries/${lib}/undelete`],
      ["GET", `/v1/libraries/${lib}/space/files`], ["GET", `/v1/libraries/${lib}/keys`], ["PUT", `/v1/libraries/${lib}/keys`, { keys: [] }], ["POST", `/v1/libraries/${lib}/encrypt`, {}], ["POST", `/v1/libraries/${lib}/decrypt`, {}],
      ["POST", "/v1/libraries", { name: "x", format: 6 }], ["POST", "/v1/workspaces", { name: "x" }], ["PATCH", `/v1/workspaces/${w.id}`, { members: [] }], ["DELETE", `/v1/workspaces/${w.id}`],
      ["POST", "/v1/pair"], ["POST", "/v1/selfhost/key"], ["GET", "/v1/me/space"], ["POST", "/v1/me/export", {}], ["GET", "/v1/me/export"], ["GET", "/v1/me/old-apps"], ["GET", "/v1/keys/log"], ["POST", "/v1/keys/log", {}], ["DELETE", "/v1/sessions?device=id-mac-000"], ["DELETE", "/v1/me", { confirm: "x" }],
    ] as [string, string, unknown?][]) expect([m, path, await status(call(dan, m, path, b))]).toEqual([m, path, 403]);
    // Signing out ends his sessions, never the owner's.
    expect(await status(call(dan, "DELETE", "/v1/sessions"))).toBe(200);
    expect(await status(call(dan, "GET", "/v1/me"))).toBe(401);
    expect(await status(call(boss, "GET", "/v1/me"))).toBe(200);
  });

  it("ends at once for whoever is taken out, an open feed too", async () => {
    const lib = await newLibrary(boss, "Live");
    const w = await shared("Feed", [lib], ["eli@corp.test", "fay@corp.test"]);
    const [eli, fay] = [await person("eli@corp.test"), await person("fay@corp.test")];
    const open = async (t: string) => {
      const r = await SELF.fetch(`${BASE}/v1/libraries/${lib}/live?protocol=1`, { headers: { Upgrade: "websocket", Authorization: `Bearer ${t}` } });
      if (r.webSocket) r.webSocket.accept();
      return r;
    };
    const ws = (await open(eli)).webSocket!;
    const closed = new Promise<number>((ok) => ws.addEventListener("close", (e) => ok(e.code)));
    expect((await body<Workspace>(call(boss, "PATCH", `/v1/workspaces/${w.id}`, { members: ["fay@corp.test"] }))).members.map((m) => m.email)).toEqual(["fay@corp.test"]);
    expect(await closed).toBe(4401);
    expect((await open(eli)).status).toBe(404);
    expect(await status(call(eli, "GET", `/v1/libraries/${lib}/head`))).toBe(404);
    expect((await open(fay)).status).toBe(101);
    // The folder taken out of it, then the workspace ended: the folder stays the owner's.
    await call(boss, "PATCH", `/v1/workspaces/${w.id}`, { libraries: [] });
    expect(await status(call(fay, "GET", `/v1/libraries/${lib}/head`))).toBe(404);
    await call(boss, "PATCH", `/v1/workspaces/${w.id}`, { libraries: [lib] });
    expect(await status(call(fay, "GET", `/v1/libraries/${lib}/head`))).toBe(200);
    expect(await status(call(boss, "DELETE", `/v1/workspaces/${w.id}`))).toBe(200);
    expect(await status(call(fay, "GET", `/v1/libraries/${lib}/head`))).toBe(404);
    expect(await status(call(boss, "GET", `/v1/libraries/${lib}/head`))).toBe(200);
    expect(await inDO(libraryStub(lib), (_, s) => s.getWebSockets().filter((x) => x.readyState === WebSocket.OPEN).length)).toBe(0);
  });

  it("takes only people who could sign in, and folders that are the owner's", async () => {
    const w = await body<Workspace>(call(boss, "POST", "/v1/workspaces", { name: "  Checks " }));
    expect(w.name).toBe("Checks");
    expect(await status(call(boss, "POST", "/v1/workspaces", { name: " " }))).toBe(400);
    for (const b of [{ members: ["x@elsewhere.test"] }, { members: ["nobody"] }, { members: "x" }, { libraries: ["nope"] }, { name: "" }]) expect([b, await status(call(boss, "PATCH", `/v1/workspaces/${w.id}`, b))]).toEqual([b, 400]);
    expect((await body<Workspace>(call(boss, "PATCH", `/v1/workspaces/${w.id}`, { libraries: [`l_${"a".repeat(26)}`] }))).libraries).toEqual([]);
    expect(await status(call(boss, "PATCH", "/v1/workspaces/w_none", { name: "x" }))).toBe(404);
    // A folder is in one workspace at most: sharing it again moves it.
    const lib = await newLibrary(boss, "Moves");
    const [a, b] = [await shared("A", [lib], []), await shared("B", [lib], [])];
    const now = (await body<Workspaces>(call(boss, "GET", "/v1/workspaces"))).workspaces;
    expect([a, b].map((x) => now.find((y) => y.id === x.id)!.libraries)).toEqual([[], [lib]]);
    expect((await body<Library>(call(boss, "GET", `/v1/libraries/${lib}`))).name).toBe("Moves");
    expect(await put(boss, "blob", enc.encode("still the owner's\n"))).toMatch(/^[0-9a-f]{40}$/);
  });
});

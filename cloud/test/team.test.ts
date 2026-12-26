// People on a self-hosted server (docs/design/cloud-teams.md): one workspace for the whole server, like Outline.
// Anyone at the company's Google domain may sign in, see and edit all collections in that workspace, and make new
// ones; renaming, deleting and server administration stay the owner's.
import { SELF } from "cloudflare:test";
import { beforeAll, describe, expect, it } from "vitest";
import { SignJWT, createLocalJWKSet, exportJWK, generateKeyPair } from "jose";
import api from "../api/src/index";
import { standInGoogle } from "../api/src/auth";
import { P, type Libraries, type Library, type LibraryAccess, type Me, type SignedIn, type Status, type Workspace, type Workspaces } from "../shared/api";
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

describe("signing in with Google", () => {
  it("says it can, and lets in the company's accounts only", async () => {
    const st = await body<Status>(call(null, "GET", "/v1/status"));
    expect(st.server?.google).toEqual({ client_id: "test.apps.googleusercontent.com", domains: ["corp.test"] });
    expect(st.server?.workspace).toBe("corp.test");
    expect(await status(google("dev:x@elsewhere.test"))).toBe(403);
    expect(await status(google("dev:x@corp.test.elsewhere.test"))).toBe(403);
    // An id token handed over as one, not by the code this server trades, is not taken.
    expect(await status(call(null, "POST", "/v1/auth/google", { id_token: "dev:a@corp.test", device_id: "d", device_name: "d", platform: "macos" }))).toBe(400);
    const me = await body<Me>(call(await person("ann@corp.test"), "GET", "/v1/me"));
    expect(me.user).toMatchObject({ email: "ann@corp.test", plan: "member" });
    expect(me.user.id).not.toBe("u_owner");
    // With OWNER_EMAIL set, a device paired with the key already goes by that account, and takes Google's name once they sign in.
    expect((await body<Me>(call(boss, "GET", "/v1/me"))).user).toMatchObject({ id: "u_owner", email: "boss@corp.test", name: "boss" });
    // The owner's address is the owner, as the key is.
    expect((await body<Me>(call(await person("boss@corp.test"), "GET", "/v1/me"))).user.id).toBe("u_owner");
    // And goes by their Google name from then on, on a device connected with the key too.
    expect((await body<Me>(call(boss, "GET", "/v1/me"))).user).toMatchObject({ id: "u_owner", email: "boss@corp.test", name: "boss" });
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

describe("the server's one workspace", () => {
  it("puts every collection in the one workspace for everyone who signs in", async () => {
    const lib = await newLibrary(boss, "Handbook");
    const first = await commit(boss, { "a.md": "one\n" }, null);
    await move(boss, lib, null, first);
    const [bea, cal] = [await person("bea@corp.test"), await person("cal@corp.test")];

    for (const who of [boss, bea, cal]) {
      const libs = (await body<Libraries>(call(who, "GET", "/v1/libraries"))).libraries;
      expect(libs.find((l) => l.id === lib)).toMatchObject({ id: lib, name: "Handbook", workspace: "w_company" });
    }
    const ws = (await body<Workspaces>(call(bea, "GET", "/v1/workspaces"))).workspaces;
    expect(ws.length).toBe(1);
    expect(ws[0]).toMatchObject({ id: "w_company", role: "member", everyone: true });
    expect(ws[0].libraries).toContain(lib);
    expect(ws[0].members.map((m) => m.email)).toContain("bea@corp.test");

    const second = await commit(bea, { "a.md": "two\n" }, first);
    expect((await move(bea, lib, first, second)).seq).toBe(2);
    expect(await body(call(cal, "GET", `/v1/libraries/${lib}/head`))).toMatchObject({ commit: second });
    expect(await status(call(bea, "GET", `/v1/libraries/${lib}/log`))).toBe(200);
    expect(await put(bea, "blob", enc.encode("from bea\n"))).toMatch(/^[0-9a-f]{40}$/);
  });

  it("takes WORKSPACE_NAME and lets members make collections, never a second workspace", async () => {
    const ina = await person("ina@corp.test");
    const E2 = { ...E, WORKSPACE_NAME: " Corp Inc " } as any;
    const ask = (who: string | null, m: string, path: string, b?: unknown) => api.fetch(new Request(`${BASE}${path}`, { method: m, headers: { "Quiet-Protocol": String(P.protocol), "Content-Type": "application/json", ...(who ? { Authorization: `Bearer ${who}` } : {}) }, body: b === undefined ? undefined : JSON.stringify(b) }), E2, { waitUntil() {}, passThroughOnException() {} } as any) as Promise<Response>;
    expect((await body<Status>(ask(null, "GET", "/v1/status"))).server?.workspace).toBe("Corp Inc");
    const mine = async (who: string) => (await body<Workspaces>(ask(who, "GET", "/v1/workspaces"))).workspaces;
    expect(await mine(ina)).toMatchObject([{ id: "w_company", name: "Corp Inc", role: "member", everyone: true }]);

    // Made with or without `workspace`: both join the one workspace.
    const made = await body<Library>(ask(ina, "POST", "/v1/libraries", { name: "Ideas", format: 6 }));
    const made2 = await body<Library>(ask(ina, "POST", "/v1/libraries", { name: "Roadmap", format: 6, workspace: "w_company" }));
    expect(made.workspace).toBe("w_company");
    expect((await mine(ina))[0].libraries).toEqual(expect.arrayContaining([made.id, made2.id]));
    expect((await body<Libraries>(ask(boss, "GET", "/v1/libraries"))).libraries.map((l) => l.id)).toEqual(expect.arrayContaining([made.id, made2.id]));
    const joe = await person("joe@corp.test");
    expect((await move(joe, made.id, null, await commit(joe, { "a.md": "hi\n" }, null))).seq).toBe(1);

    // No other workspace can be named, made or deleted.
    expect(await status(ask(ina, "POST", "/v1/libraries", { name: "x", format: 6, workspace: "w_other" }))).toBe(404);
    expect(await status(ask(boss, "POST", "/v1/workspaces", { name: "Second" }))).toBe(400);
    expect(await status(ask(boss, "DELETE", "/v1/workspaces/w_company"))).toBe(400);
    // WORKSPACE_NAME wins over PATCH; without WORKSPACE_NAME, PATCH renames the one workspace.
    await ask(boss, "PATCH", "/v1/workspaces/w_company", { name: "Other" });
    expect((await mine(ina))[0].name).toBe("Corp Inc");
    expect((await body<Workspace>(call(boss, "PATCH", "/v1/workspaces/w_company", { name: "  Our Team " }))).name).toBe("Our Team");
    expect(await status(call(boss, "PATCH", "/v1/workspaces/w_company", { name: " " }))).toBe(400);
    expect(await status(call(boss, "PATCH", "/v1/workspaces/w_other", { name: "x" }))).toBe(404);
  });

  it("leaves deleting, renaming and server administration to the owner", async () => {
    const lib = await newLibrary(boss, "Managed");
    const dan = await person("dan@corp.test");
    for (const [m, path, b] of [
      ["PATCH", `/v1/libraries/${lib}`, { name: "x" }], ["DELETE", `/v1/libraries/${lib}`], ["POST", `/v1/libraries/${lib}/history/clear`, {}], ["POST", `/v1/libraries/${lib}/purge`], ["POST", `/v1/libraries/${lib}/undelete`],
      ["GET", `/v1/libraries/${lib}/space/files`], ["GET", `/v1/libraries/${lib}/keys`], ["PUT", `/v1/libraries/${lib}/keys`, { keys: [] }], ["POST", `/v1/libraries/${lib}/encrypt`, {}], ["POST", `/v1/libraries/${lib}/decrypt`, {}],
      ["POST", "/v1/workspaces", { name: "x" }], ["PATCH", "/v1/workspaces/w_company", { name: "x" }], ["DELETE", "/v1/workspaces/w_company"],
      ["POST", "/v1/pair"], ["POST", "/v1/selfhost/key"], ["GET", "/v1/me/space"], ["POST", "/v1/me/export", {}], ["GET", "/v1/me/export"], ["GET", "/v1/me/old-apps"], ["GET", "/v1/keys/log"], ["POST", "/v1/keys/log", {}], ["DELETE", "/v1/sessions?device=id-mac-000"], ["DELETE", "/v1/me", { confirm: "x" }],
    ] as [string, string, unknown?][]) expect([m, path, await status(call(dan, m, path, b))]).toEqual([m, path, 403]);
    // Revoking his sessions closes his live feed too, never the owner's.
    const r = await SELF.fetch(`${BASE}/v1/libraries/${lib}/live?protocol=1`, { headers: { Upgrade: "websocket", Authorization: `Bearer ${dan}` } });
    const ws = r.webSocket!;
    ws.accept();
    const closed = new Promise<number>((ok) => ws.addEventListener("close", (e) => ok(e.code)));
    expect(await status(call(dan, "DELETE", "/v1/sessions"))).toBe(200);
    expect(await closed).toBe(4401);
    expect(await status(call(dan, "GET", "/v1/me"))).toBe(401);
    expect(await status(call(boss, "GET", "/v1/me"))).toBe(200);
    expect(await inDO(libraryStub(lib), (_, s) => s.getWebSockets().filter((x) => x.readyState === WebSocket.OPEN).length)).toBe(0);
  });

  it("tells a browser's other tab of an edit, and not the tab that made it", async () => {
    const r = await call(null, "POST", "/v1/auth/google", { code: "dev:tab@corp.test", code_verifier: "v", redirect_uri: "http://127.0.0.1:1", nonce: "n", device_id: "browser-0001", device_name: "Brave", platform: "web" });
    const t = ((await r.json()) as SignedIn).token;
    const lib = (await body<Library>(call(t, "POST", "/v1/libraries", { name: "Tabs", format: P.format }))).id;
    const tab = async (id: string) => {
      const ws = (await SELF.fetch(`${BASE}/v1/libraries/${lib}/live?protocol=${P.protocol}&caps=peers&device=browser-0001-${id}`, { headers: { Upgrade: "websocket", "Sec-WebSocket-Protocol": `quiet, bearer.${t}` } })).webSocket!;
      const heard: any[] = [];
      ws.addEventListener("message", (e) => { heard.push(JSON.parse(e.data as string)); });
      ws.accept();
      return heard;
    };
    const a = await tab("aaaa"), b = await tab("bbbb");
    await expect.poll(() => a.filter((m) => m.type === "peers").at(-1)?.devices).toBe(1);
    const c = await commit(t, { "a.md": "hello" }, null);
    expect(await status(call(t, "POST", `/v1/libraries/${lib}/head`, { expect: null, commit: c }, { "Quiet-Device": "browser-0001-aaaa" }))).toBe(200);
    await expect.poll(() => b.filter((m) => m.type === "head").at(-1)?.commit).toBe(c);
    expect(a.some((m) => m.commit === c)).toBe(false);
  });
});

describe("roles and access", () => {
  const role = (as: string, email: string, r: string) => call(as, "PUT", `/v1/workspaces/w_company/members/${encodeURIComponent(email)}`, { role: r });
  const give = (as: string, lib: string, b: unknown) => call(as, "PATCH", `/v1/libraries/${lib}/access`, b);
  const sees = async (who: string) => (await body<Libraries>(call(who, "GET", "/v1/libraries"))).libraries;
  const space = async (who: string) => (await body<Workspaces>(call(who, "GET", "/v1/workspaces"))).workspaces[0];
  const live = async (who: string, lib: string) => SELF.fetch(`${BASE}/v1/libraries/${lib}/live?protocol=1`, { headers: { Upgrade: "websocket", Authorization: `Bearer ${who}` } });

  it("keeps a private collection to those it was given to, everywhere it could show", async () => {
    const [ann, bob] = [await person("p-ann@corp.test"), await person("p-bob@corp.test")];
    const lib = (await body<Library>(call(ann, "POST", "/v1/libraries", { name: "Payroll", format: P.format }))).id;
    const c = await commit(ann, { "a.md": "one\n" }, null);
    await move(ann, lib, null, c);
    const ws = (await live(bob, lib)).webSocket!;
    ws.accept();
    const closed = new Promise<number>((ok) => ws.addEventListener("close", (e) => ok(e.code)));

    // Who made it manages it; a colleague doesn't, though they may edit it.
    expect((await sees(ann)).find((l) => l.id === lib)?.access).toBe("manage");
    expect((await sees(bob)).find((l) => l.id === lib)?.access).toBe("edit");
    expect(await status(give(bob, lib, { everyone: "none" }))).toBe(403);
    expect(await body(give(ann, lib, { everyone: "none" }))).toEqual({ everyone: "none", people: [{ email: "p-ann@corp.test", level: "manage" }] } satisfies LibraryAccess);
    expect(await closed).toBe(4403);

    expect((await sees(bob)).some((l) => l.id === lib)).toBe(false);
    expect((await space(bob)).libraries).not.toContain(lib);
    for (const [m, path, b] of [["GET", ""], ["GET", "/head"], ["GET", "/log"], ["POST", "/changes", { from: null }], ["POST", "/history", { path: "a.md" }], ["GET", "/access"], ["PATCH", "/access", { everyone: "edit" }], ["POST", "/head", { expect: c, commit: c }], ["POST", "/restore", { commit: c }], ["PATCH", "", { name: "x" }], ["DELETE", ""]] as [string, string, unknown?][])
      expect([m, path, await status(call(bob, m, `/v1/libraries/${lib}${path}`, b))]).toEqual([m, path, 404]);
    expect((await live(bob, lib)).status).toBe(404);
    expect((await sees(boss)).find((l) => l.id === lib)).toMatchObject({ private: true });

    // Given to him to read; then to edit; then taken back.
    await give(ann, lib, { people: { "P-Bob@corp.test": "view" } });
    expect((await sees(bob)).find((l) => l.id === lib)).toMatchObject({ access: "view", private: true });
    expect(await status(call(bob, "GET", `/v1/libraries/${lib}/head`))).toBe(200);
    const next = await commit(bob, { "a.md": "two\n" }, c);
    for (const [path, b] of [["/head", { expect: c, commit: next }], ["/commit", {}], ["/restore", { commit: c }], ["/access", { everyone: "edit" }]] as [string, unknown][])
      expect([path, await status(call(bob, path === "/access" ? "PATCH" : "POST", `/v1/libraries/${lib}${path}`, b))]).toEqual([path, 403]);
    await give(ann, lib, { people: { "p-bob@corp.test": "edit" } });
    expect((await move(bob, lib, c, next)).seq).toBe(2);
    await give(ann, lib, { people: { "p-bob@corp.test": null } });
    expect(await status(call(bob, "GET", `/v1/libraries/${lib}/head`))).toBe(404);
    for (const bad of [{ everyone: "manage" }, { people: { "p-bob@corp.test": "owner" } }, { people: { nobody: "view" } }]) expect(await status(give(ann, lib, bad))).toBe(400);
  });

  it("lets a viewer read and change nothing, whatever a collection says", async () => {
    const lib = await newLibrary(boss, "Rules"), c = await commit(boss, { "a.md": "one\n" }, null);
    await move(boss, lib, null, c);
    const vic = await person("vic@corp.test");
    expect(await status(role(boss, "vic@corp.test", "viewer"))).toBe(200);
    await give(boss, lib, { people: { "vic@corp.test": "manage" } });
    expect((await space(vic)).role).toBe("viewer");
    expect((await sees(vic)).find((l) => l.id === lib)?.access).toBe("view");
    expect(await status(call(vic, "GET", `/v1/libraries/${lib}/log`))).toBe(200);
    for (const [m, path, b] of [["POST", `/v1/libraries/${lib}/head`, { expect: c, commit: c }], ["POST", `/v1/libraries/${lib}/commit`, {}], ["PATCH", `/v1/libraries/${lib}`, { name: "x" }], ["PATCH", `/v1/libraries/${lib}/access`, { everyone: "none" }], ["POST", "/v1/libraries", { name: "x", format: P.format }], ["POST", "/v1/objects/upload", {}], ["PUT", `/v1/objects/${c}`, {}], ["PUT", "/v1/workspaces/w_company/members/vic%40corp.test", { role: "admin" }]] as [string, string, unknown][])
      expect([m, path, await status(call(vic, m, path, b))]).toEqual([m, path, 403]);
  });

  it("lets an admin manage people and collections, not the server, the owner or themselves", async () => {
    // Given before they first sign in.
    expect((await body<Workspace>(role(boss, "Amy@corp.test", "admin"))).members).toContainEqual({ email: "amy@corp.test", name: null, picture: null, role: "admin" });
    const [amy, max] = [await person("amy@corp.test"), await person("max@corp.test")];
    expect((await space(max)).members.find((m) => m.email === "amy@corp.test")).toEqual({ email: "amy@corp.test", name: "amy", picture: null, role: "admin" });
    const lib = (await body<Library>(call(max, "POST", "/v1/libraries", { name: "Max's", format: P.format }))).id;
    await give(max, lib, { everyone: "none" });
    expect((await sees(amy)).find((l) => l.id === lib)).toMatchObject({ access: "manage", private: true });
    expect(await status(call(max, "PATCH", `/v1/libraries/${lib}`, { name: "Plans" }))).toBe(200);
    expect(await status(call(max, "DELETE", `/v1/libraries/${lib}`))).toBe(403);
    expect(await status(call(amy, "DELETE", `/v1/libraries/${lib}`))).toBe(200);
    expect((await body<Libraries>(call(max, "GET", "/v1/libraries?deleted=1"))).libraries).toEqual([]);
    expect((await body<Libraries>(call(amy, "GET", "/v1/libraries?deleted=1"))).libraries.map((l) => l.id)).toContain(lib);
    expect(await status(call(amy, "POST", `/v1/libraries/${lib}/undelete`))).toBe(200);

    expect(await status(role(max, "max@corp.test", "admin"))).toBe(403);
    expect(await status(role(amy, "amy@corp.test", "member"))).toBe(400);
    expect(await status(role(amy, "boss@corp.test", "suspended"))).toBe(400);
    expect(await status(role(amy, "max@corp.test", "owner"))).toBe(400);
    expect(await status(role(amy, "max", "viewer"))).toBe(400);
    for (const [m, path] of [["POST", "/v1/pair"], ["POST", "/v1/selfhost/key"], ["GET", "/v1/me/space"], ["POST", `/v1/libraries/${lib}/history/clear`], ["POST", `/v1/libraries/${lib}/purge`]]) expect([path, await status(call(amy, m, path, m === "GET" ? undefined : {}))]).toEqual([path, 403]);
  });

  it("signs out who is suspended, and lets them in again only once that is taken back", async () => {
    const sam = await person("sam@corp.test");
    expect((await space(sam)).members.some((m) => m.email === "sam@corp.test")).toBe(true);
    await role(boss, "sam@corp.test", "suspended");
    expect(await status(call(sam, "GET", "/v1/libraries"))).toBe(401);
    expect(await status(google("dev:sam@corp.test"))).toBe(403);
    expect((await space(boss)).members).toContainEqual({ email: "sam@corp.test", name: "sam", picture: null, role: "suspended" });
    expect((await space(await person("p-ann@corp.test"))).members.some((m) => m.email === "sam@corp.test")).toBe(false);
    // Another address from Google for the same account doesn't get around it.
    await E.DB.prepare("UPDATE users SET email = 'sam.old@corp.test' WHERE email = 'sam@corp.test'").run();
    await E.DB.prepare("UPDATE workspace_members SET email = 'sam.old@corp.test' WHERE email = 'sam@corp.test'").run();
    expect(await status(google("dev:sam@corp.test"))).toBe(403);
    await role(boss, "sam@corp.test", "member");
    expect(await status(call(await person("sam@corp.test"), "GET", "/v1/libraries"))).toBe(200);
  });
});

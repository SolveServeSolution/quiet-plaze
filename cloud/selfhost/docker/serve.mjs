// Quiet's sync server (../worker.js) on a machine of one's own: Cloudflare's own runtime, workerd, run by
// miniflare, with everything it keeps under DATA (docs/selfhost/docker.md). It speaks plain HTTP to the
// Caddy beside it only: miniflare answers /cdn-cgi/… and MF-… headers itself, which the Caddyfile stops,
// so this port is never published.
import { Miniflare } from "miniflare";

const env = process.env, given = (...names) => Object.fromEntries(names.filter((n) => env[n]?.trim()).map((n) => [n, env[n].trim()]));
if (!(env.QUIET_KEY?.trim().length >= 16)) { console.error("Set QUIET_KEY in .env: 16 or more random characters."); process.exit(1); }
const data = env.DATA ?? "/data";
const mf = new Miniflare({
  host: env.HOST ?? "0.0.0.0", port: Number(env.PORT ?? 8787), cf: false,
  modules: true, scriptPath: env.WORKER ?? "worker.js", compatibilityDate: "2026-08-01", compatibilityFlags: ["nodejs_compat"],
  bindings: { MODE: "selfhost", SERVER_VERSION: "docker", QUOTA_BYTES: String(Math.round(Number(env.QUOTA_GB || 50) * 1024 ** 3)),
    ...given("QUIET_KEY", "PUBLIC_URL", "GOOGLE_DESKTOP_CLIENT_ID", "GOOGLE_DESKTOP_CLIENT_SECRET", "GOOGLE_WEB_CLIENT_ID", "GOOGLE_WEB_CLIENT_SECRET", "GOOGLE_DOMAINS", "OWNER_EMAIL", "WORKSPACE_NAME", "ALLOWED_ORIGINS") },
  d1Databases: { DB: "quiet-sync" },
  durableObjects: Object.fromEntries(["Library", "Account", "Limiter", "Blobs"].map((c) => [c.toUpperCase(), { className: c, useSQLite: true }])),
  d1Persist: `${data}/d1`, durableObjectsPersist: `${data}/do`,
});
await mf.ready;
// A lost key: one set from the app is kept in the database and wins over QUIET_KEY; this forgets it.
if (env.RESET_KEY === "1") await (await mf.getD1Database("DB")).prepare("DELETE FROM selfhost WHERE k = 'key_hash'").run().catch((e) => { if (!/no such table/.test(String(e))) throw e; });
console.log("Quiet sync server is up");
for (const s of ["SIGTERM", "SIGINT"]) process.on(s, async () => { await mf.dispose(); process.exit(0); });

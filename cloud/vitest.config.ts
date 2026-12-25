import { cloudflareTest, readD1Migrations } from "@cloudflare/vitest-pool-workers";
import { defineConfig } from "vitest/config";

// Three Workers: Quiet's service (api/wrangler.jsonc, env dev), a self-hosted server and one with people on it
// (api/wrangler.selfhost.jsonc), which migrates its D1 itself and so gets no setup file.
export default defineConfig({
  test: {
    testTimeout: 60_000,
    projects: [
      {
        plugins: [cloudflareTest(async () => ({
          wrangler: { configPath: "./api/wrangler.jsonc", environment: "dev" },
          miniflare: { bindings: { TEST_MIGRATIONS: await readD1Migrations("./migrations") } },
        }))],
        test: { name: "service", include: ["test/**/*.test.ts"], exclude: ["test/selfhost*.test.ts", "test/team*.test.ts"], setupFiles: ["./test/setup.ts"], testTimeout: 60_000 },
      },
      {
        plugins: [cloudflareTest(async () => ({ wrangler: { configPath: "./api/wrangler.selfhost.jsonc" } }))],
        test: { name: "selfhost", include: ["test/selfhost*.test.ts"], testTimeout: 60_000 },
      },
      {
        // A self-hosted server with Google set up for a company (team.ts); `dev:<email>` stands in for Google's code.
        plugins: [cloudflareTest(async () => ({
          wrangler: { configPath: "./api/wrangler.selfhost.jsonc" },
          miniflare: { bindings: { ENVIRONMENT: "dev", DEV_AUTH: "1", GOOGLE_DESKTOP_CLIENT_ID: "test.apps.googleusercontent.com", GOOGLE_DESKTOP_CLIENT_SECRET: "test", GOOGLE_DOMAINS: "corp.test", OWNER_EMAIL: "boss@corp.test" } },
        }))],
        test: { name: "team", include: ["test/team*.test.ts"], testTimeout: 60_000 },
      },
    ],
  },
});

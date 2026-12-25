# Quiet's sync server with Docker

The same server as [the Cloudflare one](README.md), on a machine of your own: a VPS or a computer in the office. Files, history and the database stay on its disk. Good for one person's devices, and for a small company that signs in with Google and shares workspaces.

You need a machine with Docker Compose that stays on, a domain name pointing at it, and ports 80 and 443 reachable (Caddy gets the HTTPS certificate by itself). Quiet only connects over HTTPS.

## Set up

In a checkout of this repository on that machine:

```sh
cd cloud/selfhost/docker
cp .env.example .env
openssl rand -hex 32        # the server's key
```

Fill in `QUIET_DOMAIN` and `QUIET_KEY` in `.env`, then:

```sh
docker compose up -d --build
```

Connect the first computer: in Quiet, Settings › Sync › Your own server, paste `https://<QUIET_DOMAIN>/pair#<QUIET_KEY>`. Whoever has the key is the owner, so keep it and `.env` to yourself. Add your other devices with Add Device there.

## On Dokploy

Dokploy's proxy already has ports 80 and 443 and gets the certificate, so it uses its own file, `dokploy.yaml`.

1. In a project: Create Service › Compose, type **Docker Compose** (not Stack: it can't build).
2. **General**: this repository and branch, compose path `./cloud/selfhost/docker/dokploy.yaml`.
3. **Environment**: `QUIET_DOMAIN` (without `https://`) and `QUIET_KEY` (from `openssl rand -hex 32`); for a company, the four Google lines [below](#google-sign-in) too.
4. **Domains**: the same domain, service `quiet-web`, port `80`, HTTPS on with Let's Encrypt. Its DNS must point at the Dokploy server. Never give `quiet-sync` a domain.
5. **Deploy**. Then connect the first computer as in Set up above.

- **"Pool overlaps with other one on this address space":** set `QUIET_SUBNET` under Environment to a free private range, such as `10.214.80.0/28`. Leave Isolated Deployments off.
- **Back up:** Volume Backups, service `quiet-sync`, volume `data`, with **Turn off Container** on.
- **Upgrade:** deploy again after the branch has moved.
- **A lost key:** set a new `QUIET_KEY` and `RESET_KEY=1` under Environment, deploy, then remove `RESET_KEY` and deploy again.
- Deleting the service with "delete volumes" ticked deletes all synced data on the server.

## Google sign-in

With this, anyone with a Google account at your company's domain can sign in to the server. They see only the workspaces you share with them. It needs Google Workspace: a plain Google account made with a company address is refused.

1. In [Google Cloud Console](https://console.cloud.google.com/), signed in with your company account, make a project. Under **Google Auth Platform**, set the audience to **Internal**.
2. Under **Clients**, create an OAuth client of type **Desktop app**. No redirect address is needed.
3. Put its ID and secret in `.env`, with your domain and your own address:

   ```sh
   GOOGLE_DESKTOP_CLIENT_ID=….apps.googleusercontent.com
   GOOGLE_DESKTOP_CLIENT_SECRET=…
   GOOGLE_DOMAINS=example.com
   OWNER_EMAIL=you@example.com
   ```

4. `docker compose up -d`

The machine must be able to reach Google.

**Sharing.** On the owner's computer: Settings › Sync › Shared Workspaces › New Shared Workspace… Name it, tick folders that already sync, add people by their address. Members can edit everything in it; only the owner changes its folders and people.

**Joining.** On a member's computer: Settings › Sync, turn on Cloud Sync, choose their own server, paste `https://<QUIET_DOMAIN>`, then Sign in with Google and Open on This Computer. This is in the desktop app only.

**Leaving.** Take the person out of the workspace: their sync stops at once. What they already have on their computer stays there. Suspending their Google account alone is not enough: a sign-in lasts up to 30 days.

## Back up

Everything is in the volume `data`. Stop the server while copying it, so the copy is whole:

```sh
docker compose stop quiet
docker compose run --rm --no-deps --user root -v "$PWD:/out" quiet tar czf /out/quiet-backup.tgz -C /data .
docker compose up -d
```

Keep the copy, and `.env`, on another machine. To restore, on a machine where the server has no data yet (this replaces nothing, it only adds files):

```sh
docker compose run --rm --no-deps --user root -v "$PWD:/in" quiet tar xzpf /in/quiet-backup.tgz -C /data
docker compose up -d
```

`docker compose down -v` deletes the data. Plain `down` does not.

## Upgrade

Back up, then:

```sh
git pull
docker compose up -d --build
```

The database is brought up to date by itself. Quiet's Upgrade button is only for servers on Cloudflare.

## A lost key

Changing the key in Quiet replaces the one in `.env`. If nobody has a working key any more, set a new `QUIET_KEY` in `.env` and run:

```sh
RESET_KEY=1 docker compose up -d
docker compose up -d
```

Connected devices stay connected.

## Security

- Only Caddy is published. Don't add `ports` to `quiet`: Caddy closes addresses of the runtime that must not be reachable.
- Traffic is encrypted with HTTPS. Files on the disk are not encrypted by Quiet; use an encrypted disk if the machine could be stolen. Whoever runs the machine can read them.
- `QUOTA_GB` (50) is the most the server stores.

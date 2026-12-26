# Quiet's sync server with Docker

The same server as [the Cloudflare one](README.md), on a machine of your own: a VPS or a computer in the office. Files, history and the database stay on its disk. Good for one person's devices, and for a small company that signs in with Google and shares one workspace.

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
3. **Environment**: `QUIET_DOMAIN` (without `https://`) and `QUIET_KEY` (from `openssl rand -hex 32`); for a company, the Google lines [below](#google-sign-in) too.
4. **Domains**: the same domain, service `quiet-web`, port `80`, HTTPS on with Let's Encrypt. Its DNS must point at the Dokploy server. Never give `quiet-sync` a domain.
5. **Deploy**. Then connect the first computer as in Set up above.

- **"Pool overlaps with other one on this address space":** set `QUIET_SUBNET` under Environment to a free private range, such as `10.214.80.0/28`. Leave Isolated Deployments off.
- **Back up:** Volume Backups, service `quiet-sync`, volume `data`, with **Turn off Container** on.
- **Upgrade:** deploy again after the branch has moved.
- **A lost key:** set a new `QUIET_KEY` and `RESET_KEY=1` under Environment, deploy, then remove `RESET_KEY` and deploy again.
- Deleting the service with "delete volumes" ticked deletes all synced data on the server.

## On the web

The server's address is also Quiet in the browser: open `https://<QUIET_DOMAIN>`. It is this repository's web client, signed in to this server and no other, with data tables (boards and timelines too). It is not app.quiet.md, which runs Quiet's own code and stores nothing here.

Signed out, it is a sign-in page and nothing else.

- **The owner:** Sign in with Google as `OWNER_EMAIL`, or choose Sign in with the server’s key and paste `QUIET_KEY`. Signed in with Google, the server goes by that name and picture; by the key alone, by its address.
- **Members:** Sign in with Google, once the web client [below](#google-sign-in) is set up. The server's one workspace is at the top of the sidebar, with every collection on the server below it; new ones appear by themselves. A **collection** is what the desktop app calls a top-level folder: documents go in it, and under one another, with no folders between. Anyone can make one (the + beside Collections); renaming and deleting them is the owner's.
- What others write shows up within a second or two of their typing, a new collection within a few seconds. Two people typing in the same paragraph is not merged letter by letter: both versions are kept, to choose from.
- The server's own page is at `/server`.
- Not on the web: more than the one workspace, folders on the computer, global shortcuts and printing.

The files are in `cloud/selfhost/docker/site/`, built ahead so the server needn't compile anything. After changing the app, build them again (needs what [web/README.md](../../web/README.md) lists, and `brew install llvm`), then commit and deploy:

```sh
OWN=1 web/build-cloud.sh cloud/selfhost/docker/site
```

## Google sign-in

With this, anyone with a Google account at your company's domain can sign in to the server, and open and edit every collection on it that isn't [limited to some](#people-and-access). It needs Google Workspace: a plain Google account made with a company address is refused.

1. In [Google Cloud Console](https://console.cloud.google.com/), signed in with your company account, make a project. Under **Google Auth Platform**, set the audience to **Internal**.
2. Under **Clients**, create an OAuth client of type **Desktop app**. No redirect address is needed.
3. Put its ID and secret in `.env`, with your domain and your own address:

   ```sh
   GOOGLE_DESKTOP_CLIENT_ID=….apps.googleusercontent.com
   GOOGLE_DESKTOP_CLIENT_SECRET=…
   GOOGLE_DOMAINS=example.com
   OWNER_EMAIL=you@example.com
   ```

4. For the web, create a second client of type **Web application**, with the authorized redirect URI `https://<QUIET_DOMAIN>/` (the `/` at the end matters), and add:

   ```sh
   GOOGLE_WEB_CLIENT_ID=….apps.googleusercontent.com
   GOOGLE_WEB_CLIENT_SECRET=…
   ```

   Either client works without the other: the first is for the desktop app, the second for the web.
5. `docker compose up -d`

The machine must be able to reach Google.

**One workspace.** The server is one workspace, as in Outline: every folder synced to it is in it, open to everyone who signs in until you [say otherwise](#people-and-access). That includes the owner's, from the moment it is synced. `WORKSPACE_NAME` is what it is called (without it, your domain). Its logo, on the web, is `cloud/selfhost/docker/brand/logo.png` (square; none there: a letter).

**Coming from an earlier version** with several shared workspaces or a Personal one: once this version is deployed, all their folders are in the one workspace. Before deploying, take off the server (Settings › Sync, Remove from Cloud) any folder that wasn't shared with everyone and shouldn't be.

**Joining.** On the web: open `https://<QUIET_DOMAIN>` and Sign in with Google. On a member's computer: Settings › Sync, turn on Cloud Sync, choose their own server, paste `https://<QUIET_DOMAIN>`, then Sign in with Google and Open on This Computer. Not on a phone yet.

**Leaving.** Set the person to Suspended (below): they are signed out at once and can't sign in again. Suspend their Google account too; by itself that takes up to 30 days here, when the sign-in they have runs out. What they already have on their computer stays there.

### People and access

Settings › Sync › Shared Workspace › **People & access**, in the app and on the web. A person's role holds everywhere:

| Role | |
|---|---|
| Owner | Everything. One: whoever has the server's key, or signs in as `OWNER_EMAIL` |
| Admin | Opens and manages every collection, private ones too; deletes and restores them; changes people's roles, not the owner's or their own |
| Member | Adds collections and manages those; the others as each allows. Everyone starts as one |
| Viewer | Reads what they may open and changes nothing, whatever a collection says |
| Suspended | Signed out, and not let in |

Click a collection there, or choose **Who Can Open It…** in its … menu: **All members** can edit (as a new one starts), view, or have no access, and anyone can be given Manage, Can edit or Can view of their own, which counts instead. Someone who manages it can rename it and change who opens it.

Taken back from someone, a collection leaves their browser; on their computer it stops syncing and the files stay. There are no groups, guests from outside the domain or public links.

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

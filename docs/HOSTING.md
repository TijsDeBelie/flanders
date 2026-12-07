# Letting someone outside your network play

## How the game connects (why this is easier than it sounds)
There is no game server. Every player's browser runs the game and the browsers talk to each other over WebRTC; they find each other through public Nostr relays (the `trystero` library). So gameplay traffic never passes through anything you host. What a friend needs from you is only **the web page** (the built files in `web/dist`) served over **HTTPS** (signing and WebRTC need a secure context; `localhost` also counts).

That gives three options, safest first:

1. **Host the built page on a static host** (Cloudflare Pages, GitHub Pages, Netlify; Cloudflare Pages is set up below, also for itch.io). Always on, free, and nothing on your computer is exposed. `cd web && npm run build` and publish `web/dist`. This is what I would use for anything longer than a game night.
2. **A Cloudflare quick tunnel from your computer** (below): fastest for tonight, the URL changes every time, and it only works while your computer and the tunnel are running.
3. **A named Cloudflare tunnel on your own domain**, optionally behind Cloudflare Access (only listed emails get in). Same as 2 but with a stable name and a login.

## GitHub Pages (set up in `.github/workflows/pages.yml`)
Once, in the repository: **Settings → Pages → Build and deployment → Source: GitHub Actions**. After that every push to `master`/`main` (or a manual run from the Actions tab) builds the game and publishes it at `https://<your-user>.github.io/<repo>/`. The site is public even if you keep it unlisted (and Pages on a private repository needs a paid plan). The build uses relative links (`base: './'`), so it works from that sub-path; I checked a build served from `/flanders/` loads and starts with no failed requests.

## Cloudflare Pages + itch.io (set up in `.github/workflows/cloudflare.yml`)
A GitHub Pages address contains your GitHub user name. Cloudflare Pages publishes the game at `https://<project>.pages.dev` under a project name you choose, and the free plan has no bandwidth limit. The itch.io page then only frames that address.

Why not upload the game itself to itch.io: itch.io serves every HTML game from one shared address (`html-classic.itch.zone`), so other games there could read a player's saves and private signing key from browser storage, and the game's update check would never see a new build. Framed from Cloudflare, storage stays on the game's own address and updates work as on any other host.

Once:
1. Make a free Cloudflare account. Under **My Profile → API Tokens**, create a token with the permission **Account → Cloudflare Pages → Edit**. Your **Account ID** is on the account's home page (Workers & Pages, right-hand side).
2. In the GitHub repository, **Settings → Secrets and variables → Actions**: add the secrets `CLOUDFLARE_API_TOKEN` and `CLOUDFLARE_ACCOUNT_ID`. Optionally add the variable `CF_PAGES_PROJECT` with the name you want (default `flanders-game`); it becomes the address. Pick a name that says nothing about you.
3. Run the workflow (Actions → *Publish to Cloudflare Pages* → Run workflow, or push to master). The first run creates the project. If the name was taken, Cloudflare adds a suffix: the *Publish* step prints the real address; set it as the repository variable `GAME_URL` (e.g. `https://flanders-game-abc.pages.dev/`) and run again.
4. Download the `itch-page` artifact from the run (it is `itch-page.zip`, one `index.html` that frames the game). On itch.io create a project with **Kind of project: HTML**, upload the zip, tick **This file will be played in the browser**, and under *Embed options* pick a size (e.g. 1280×720) and turn on the **Fullscreen button**. Leave *SharedArrayBuffer support* off. Use an itch.io account name that says nothing about you either.

The itch page only needs uploading again if the game's address changes: new builds are picked up by the frame automatically.

Without the two secrets the workflow does nothing (it says so in the run), so it is harmless on forks. Once this is running you may want to turn off GitHub Pages (Settings → Pages) so your user-name address is not around, and disable `.github/workflows/pages.yml`.

Things to know:
- `web/public/_headers` lets only itch.io (`*.itch.io`, `*.itch.zone`) and the site itself frame the game.
- Browsers keep a framed site's storage separately per top site: a village played on the itch.io page is not the same as one played at the `pages.dev` address directly. Move it with **Settings → Data & network → Your data** (backup and restore). Safari and browsers that block third-party cookies may limit or clear storage in frames; the game still runs, but tell players to keep a backup, or to play at the `pages.dev` address.
- *Copy invite link* inside the frame may be refused by the browser, and gives the `pages.dev` address, not the itch.io page. Players can also just agree on a World name.

## Quick tunnel, step by step
```
cd web
npm ci
npm run share            # builds the game, then serves it on http://127.0.0.1:4173 (this computer only)
# in a second terminal:
cloudflared tunnel --url http://127.0.0.1:4173
```
`cloudflared` prints an `https://something-random.trycloudflare.com` address: send it to your friend. Both of you open it, choose the same **World** name on the start screen, and you will see each other.

Install `cloudflared` from [Cloudflare's downloads](https://developers.cloudflare.com/tunnel/downloads/) (Windows: `winget install Cloudflare.cloudflared`, macOS: `brew install cloudflared`).

### Safety rules
- **Tunnel only `vite preview` (`npm run share`), never `npm run dev`.** The dev server serves your source files and has file-system routes; the preview server serves only `dist`. `vite.config.ts` pins preview to `127.0.0.1` and lets only `*.trycloudflare.com` hostnames (and anything in `ALLOWED_HOSTS=game.example.com`) reach it; other `Host` headers get a 403 (checked).
- Do not tunnel anything else: no `--url` pointing at the MCP server (`mcp/`), a database, or a folder. Run the tunnel as a normal user, not as administrator.
- A quick tunnel URL is public to anyone who has it. Cloudflare's own docs say quick tunnels are for testing, have no uptime guarantee and a request rate limit ([quick tunnels](https://developers.cloudflare.com/tunnel/get-started/quick-tunnels/)). A recent `cloudflared` can restrict a quick tunnel to listed emails ([changelog](https://developers.cloudflare.com/changelog/post/2026-10-02-protected-quick-tunnels/)); for a private session use that, or a named tunnel with Cloudflare Access.
- Stop the tunnel (Ctrl+C) when you are done.
- The Test panel (cheats) only appears on `localhost` or with `?cheats=1` in the address. Cheat commands are never accepted from the network (other players ignore them), so cheating only changes your own copy, which then drifts out of step with what others see. Debug handles for tests (`window.__game`) are only available on localhost or with `?debug=1`.

### What other players can learn about you
WebRTC connects browsers directly, so **each player can see the others' IP addresses** (that is how it works). Only play with people you are happy to share that with. Your village and signing key live in your browser's local storage; clearing site data deletes them.

## If a friend cannot connect
A tunnel only delivers the page; the game connection itself is WebRTC. Most home networks work with the free STUN servers the library uses by default. Some phone networks and offices (symmetric NAT, blocked UDP) cannot connect peer to peer and need a **TURN relay**. Enter one under **Settings → Data & network** (it is kept in that browser and used after a reload). Options: [Cloudflare TURN](https://developers.cloudflare.com/realtime/turn/) (its free tier is tied to using their SFU; otherwise it is billed per GB), a free-tier service such as ExpressTURN, or your own `coturn`. The tunnel itself cannot relay WebRTC traffic.

## Not checked from here
The sandbox this was written in cannot reach the Nostr relays, so peer discovery and a real two-computer game through a tunnel were not tested. The preview server's host check was tested with `curl`. If peers never see each other, check the browser console for relay errors and try both players on the same World name with a TURN server set.

## Security headers
GitHub Pages cannot send custom headers, so the page carries a Content-Security-Policy in a `<meta>` tag. On Cloudflare Pages or Netlify, `web/public/_headers` is published with the build and adds what a meta tag cannot (framing protection, nosniff, long caching for hashed assets). See [SECURITY.md](SECURITY.md).

## A relay for everybody (optional)
Some networks cannot connect peer to peer. You can bake a TURN relay into your build so nobody has to set one: build with `VITE_TURN_URLS=turn:your.host:3478 VITE_TURN_USERNAME=... VITE_TURN_CREDENTIAL=... npm run build` (the GitHub Pages workflow can pass these from repository variables). A player's own setting under Settings → Data & network still wins. **Anything in the build is public:** a static credential can be copied by anyone and will carry their traffic on your bill. Use a relay with a usage cap or a short-lived credential service, and rotate the secret if it leaks. No relay is configured by default, because there is no free one I could verify is safe to point everybody at. When nobody connects within 25 seconds the game now says how to set one.

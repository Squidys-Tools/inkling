# Remote access: hosted app and signaling

Access from other devices (Settings → Web access) needs three things we run:
- the hosted web app, on Vercel;
- the signaling Worker, on Cloudflare;
- the Clerk "inkling" application.

None of them stores library data. `docs/tech-stack.md` explains how they fit together.

## Signaling Worker (`packages/signal`)

`signal-deploy.yml` runs `wrangler deploy` on every push to `main` that touches the Worker. It uses the `signal-production` environment with the `CLOUDFLARE_API_TOKEN` (Workers Scripts: Edit) and `CLOUDFLARE_ACCOUNT_ID` secrets.

Set the Worker's secrets once, from `packages/signal`:

```sh
bunx wrangler secret put CLERK_PUBLISHABLE_KEY   # the production pk_live_ key; browsers then need a Clerk session
bunx wrangler secret put TURN_KEY_ID             # Cloudflare Realtime > TURN key
bunx wrangler secret put TURN_KEY_API_TOKEN
```

- **Without `CLERK_PUBLISHABLE_KEY`,** any browser from an allowed origin can join a room it knows the id of. It still cannot connect without the pairing key.
- **Without the TURN pair,** browsers get STUN only, and networks that block direct connections fail.
- **Allowed origins.** `ALLOWED_ORIGINS` in `wrangler.toml` lists the hosted origins. A Clerk token is accepted only when its `azp` is one of them.

The desktop's default server is `defaultSignalingUrl` in `packages/contracts/src/signal.ts`, the Worker's `workers.dev` URL (`wss://inkling-signal.squidlee.workers.dev`), because `getinkling.dev` is not on Cloudflare. Renaming the Worker or moving it to another account changes that URL. Installed apps only know the URL they were built with, so keep the old one serving until those builds update.

To run it locally, use `bun run dev:signal`. It is the same rooms under Bun. `PORT`, `CLERK_PUBLISHABLE_KEY`, `ALLOWED_ORIGINS` and the TURN pair come from the environment.

## Hosted app (`vite --mode hosted`)

`web-app-deploy.yml` builds `dist/hosted` and deploys it with `tools/ci/web-app-deploy.ts`, which also writes its headers to `vercel.json`. It deploys:
- **stable:** a published stable release, to `app.getinkling.dev`, in the `web-app-stable` environment;
- **nightly:** dispatched by Release after each nightly, to `nightly.getinkling.dev`, in the `web-app-nightly` environment.

Each environment needs:
- `VERCEL_WEB_APP_PROJECT_ID`, its own Vercel project;
- `VERCEL_TOKEN` and `VERCEL_ORG_ID`, shared with the site.

The repository variable `CLERK_PUBLISHABLE_KEY` holds the production publishable key. It is public, and it goes into the bundle and the CSP.

To try a build against a local signaling server and a dev app, start the app with `INKLING_SIGNALING_URL=ws://127.0.0.1:<port>` and `INKLING_HOSTED_APP_URL=<where dist/hosted is served>`. The served page's CSP must allow `ws://127.0.0.1:*`.

## Clerk

- Add both hosted origins to the production instance's allowed origins.
- Keep sign-up in waitlist mode until we open accounts.
- Sign-ups are counted in Clerk's dashboard. The apps send no analytics of their own.

# Deploying the site (Cloudflare Workers)

Production: <https://openradio.foulfoxhacks.dev> — Worker `openradio`, custom domain on the
`foulfoxhacks.dev` zone. The Worker in `services/edge` runs the same axum router as the native
server (`openradio-api` built without its `server` feature) over the JSON seed data, which
`build.rs` embeds at compile time. No database, KV or secrets are used yet.

## Requirements

- Rust with the `wasm32-unknown-unknown` target and `worker-build` 0.9 (`cargo install worker-build`).
- Node.js 22.18+; the `cf` CLI signed in (`cf auth whoami`) to the account that owns the zone.

## Deploy

```sh
cd services/edge
npm install            # cf + its Wrangler build backend (devDependencies)
worker-build --release # writes build/index.js and build/index_bg.wasm
cf deploy --dry-run    # optional: build and validate without uploading
cf deploy
```

`cloudflare.config.ts` sets the Worker name, compatibility date, entry (`build/index.js`) and
custom domain. Canonical URLs default to `https://openradio.foulfoxhacks.dev`; the Worker reads an
`OPENRADIO_BASE_URL` variable if one is bound.

## Local check

`cf dev -- --port 8787` serves the built Worker locally. Run `worker-build --release` again after
changing Rust code or seed data: the data is compiled into the Wasm module, so every data change
needs a rebuild and deploy.

## Rollback

`cf workers deployments list openradio` shows earlier versions; redeploy an older commit with the
steps above.

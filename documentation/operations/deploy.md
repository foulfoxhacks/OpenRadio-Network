# Deploying the site (Cloudflare Workers)

Production: <https://openradio.foulfoxhacks.dev> — Worker `openradio`, custom domain on the
`foulfoxhacks.dev` zone. The Worker in `services/edge` runs the same axum router as the native
server (`openradio-api` built without its `server` feature) over the JSON seed data, which
`build.rs` embeds at compile time. National FCC licence detail is too large to embed, so it lives in a
second Worker, `openradio-data` (`services/data`): static assets only (about 8,000 files: county
pages, callsign and 25 kHz frequency indexes, per-state trunked rows and callsign lists), read by
`openradio` through its `DATA` service binding. Only the counts-only `licenses/summary.json` is
embedded. Static-asset reads are free, and the free plan allows 20,000 files of up to 25 MiB each.
No database, KV or secrets are used.

## Requirements

- Rust with the `wasm32-unknown-unknown` target and `worker-build` 0.9 (`cargo install worker-build`).
- Node.js 22.18+; the `cf` CLI signed in (`cf auth whoami`) to the account that owns the zone.

## Deploy

Build the national licence data from an extracted `l_LMpriv.zip`, deploy it, then the site:

```sh
cargo run --release -p openradio-uls -- <uls dir> --state ALL --as-of <date> --out <tmp>/uls-out
cargo run --release -p openradio-api --bin license-data -- <tmp>/uls-out <tmp>/data
(cd services/data && ../edge/node_modules/.bin/cf deploy <tmp>/data)
export OPENRADIO_LICENSE_DATA=<tmp>/data   # build.rs embeds its summary; the native server and
                                           # seo-audit read the files from it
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

## Continuous deployment

`.github/workflows/deploy.yml` builds and deploys on every push to `main` that changes the site or
data, on demand, and after the weekly data refresh. It downloads the week's ULS file (cached per ISO
week), builds the national licence data, runs the release audit against it, deploys `openradio-data`
and then `openradio`, smoke-tests the
live site afterwards, and then notifies IndexNow. It needs two repository (or `production`
environment) secrets:

- `CLOUDFLARE_API_TOKEN`: an API token scoped to the account, with Account › Workers Scripts:
  Edit, and, on the `foulfoxhacks.dev` zone, Zone: Read, Workers Routes: Edit and DNS: Edit (the
  Worker is bound to a custom domain, so the deploy also manages its DNS record). A token without
  these fails the Deploy step with `403 No access to the specified resource`;
- `CLOUDFLARE_ACCOUNT_ID` (a variable of the same name also works).

Until both exist the job warns and skips deployment.

## Weekly FCC data refresh

`.github/workflows/uls-refresh.yml` runs every Monday at 09:17 UTC (the FCC publishes the weekly
`l_LMpriv.zip` on Sundays). It re-imports the Ohio licences kept in git as the test fixture, runs the
test suite and release audit, commits changed files straight to `main`, and then always calls the
deploy workflow, which rebuilds the national data from the new file. If branch protection is enabled on `main`, allow `github-actions[bot]` to push or the
commit step will fail.

The same run refreshes the sites labelled "FCC licence" (`tools/uls/licensed_sites.py`). The systems
it manages are listed in `tools/uls/licensed_sites.json`; each needs `license_holders` in its seed
file. Add a system only when the holder is the network's own operator, or when the site count agrees
with the number the agency publishes. Sites from other sources are never changed. If a system's count
falls below 80% or rises above 125% of last week's, or its licences disappear, its sites stay as they
were and the run shows a warning; if most systems are held back, the run fails and nothing is
committed. To accept a real change of that size, clear the system's `sites` in its seed file and run
the workflow again.


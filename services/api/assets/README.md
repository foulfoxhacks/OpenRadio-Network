# Brand assets

Served at `/assets/brand/*` and `/assets/fonts/*`. Each file is used only when it exists. Override the
directory with `OPENRADIO_ASSETS`.

| File | Used for |
|---|---|
| `brand/logo-mark.svg` or `brand/logo-mark.png` | Header mark (36×36), favicon, JSON-LD `Organization.logo` |
| `brand/og-card.png`, `brand/og-card.jpg` or `brand/og-card.svg` | `og:image` and `twitter:image` (`summary_large_image`). PNG width and height are read automatically |
| `fonts/orbitron.woff2` | Headings and wordmark (Orbitron, SIL OFL 1.1) |
| `fonts/montserrat.woff2` | Body and UI (Montserrat, SIL OFL 1.1) |

The OG card should be 1200×630 (1.91:1). Wider banners are cropped by most platforms. Keep the logo
inside the central safe area.

Palette (brand sheet): Midnight `#101A33` (primary), Signal Cyan `#16C7E8`, Radio Blue `#2878E7`, Wave Violet
`#7657D6`, Mint Signal `#49D6B0`, White `#F7FAFF`. Tagline: *Listen • Connect • Broadcast*.

## Playlist checker

`playlist-check.wasm` is the built browser adapter from `packages/sdrtrunk-browser`.
It is embedded in the API and Worker so both serve the same checker without runtime
compilation. After changing the adapter or playlist parser, rebuild with the committed lockfile:

```sh
rustup target add --toolchain 1.100.1 wasm32-unknown-unknown
cargo +1.100.1 build --locked --release -p openradio-sdrtrunk-browser --target wasm32-unknown-unknown
install -m 644 target/wasm32-unknown-unknown/release/openradio_sdrtrunk_browser.wasm services/api/assets/playlist-check.wasm
```

Verify the checker from `/tools/sdrtrunk/check/` in a WebAssembly-enabled browser.
The checker reads the selected files locally in browser memory. It loads the WASM asset
from OpenRadio and makes no requests with file contents.

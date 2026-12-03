# Brand assets

Served at `/assets/brand/*` and `/assets/fonts/*`. Each file is used only when it exists. Override the
directory with `OPENRADIO_ASSETS`.

| File | Used for |
|---|---|
| `brand/logo-mark.svg` or `brand/logo-mark.png` | Header mark (36×36), favicon, JSON-LD `Organization.logo` |
| `brand/og-card.png` or `brand/og-card.jpg` | `og:image` and `twitter:image` (`summary_large_image`). PNG width and height are read automatically |
| `fonts/orbitron.woff2` | Headings and wordmark (Orbitron, SIL OFL 1.1) |
| `fonts/montserrat.woff2` | Body and UI (Montserrat, SIL OFL 1.1) |

The OG card should be 1200×630 (1.91:1). Wider banners are cropped by most platforms. Keep the logo
inside the central safe area.

Palette (brand sheet): Midnight `#101A33` (primary), Signal Cyan `#16C7E8`, Radio Blue `#2878E7`, Wave Violet
`#7657D6`, Mint Signal `#49D6B0`, White `#F7FAFF`. Tagline: *Listen • Connect • Broadcast*.

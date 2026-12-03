# Third-Party Notices

This file records third-party software, datasets, media, and other materials
used or redistributed by OpenRadio-Network.

## Register

| Component or material | Version/source | License or permission | Required notice | Used in |
| --- | --- | --- | --- | --- |
| `axum` (Rust crate) | 0.8.9 | MIT | Preserve license notice in binary distributions | OpenRadio workspace |
| `csv` (Rust crate) | 1.4.0 | Unlicense/MIT | Preserve license notice in binary distributions | OpenRadio workspace |
| `http-body-util` (Rust crate) | 0.1.5 | MIT | Preserve license notice in binary distributions | OpenRadio workspace |
| `roxmltree` (Rust crate) | 0.20.0 | MIT OR Apache-2.0 | Preserve license notice in binary distributions | OpenRadio workspace |
| `serde` (Rust crate) | 1.0.229 | MIT OR Apache-2.0 | Preserve license notice in binary distributions | OpenRadio workspace |
| `serde_json` (Rust crate) | 1.0.154 | MIT OR Apache-2.0 | Preserve license notice in binary distributions | OpenRadio workspace |
| `thiserror` (Rust crate) | 2.0.21 | MIT OR Apache-2.0 | Preserve license notice in binary distributions | OpenRadio workspace |
| `tokio` (Rust crate) | 1.54.1 | MIT | Preserve license notice in binary distributions | OpenRadio workspace |
| `tower` (Rust crate) | 0.5.3 | MIT | Preserve license notice in binary distributions | OpenRadio workspace |
| SDRTrunk playlist format (interoperability only; no code copied) | v1.0.0 source read for element names | GPL-3.0 (SDRTrunk) | None required for format compatibility | `packages/sdrtrunk` |
| US Census county names and FIPS codes | Census TIGER/Line | Public domain (17 U.S.C. §105) | Attribution given as courtesy | `data/seed/regions/us-oh` |

Transitive Rust dependencies: 58 crates; licenses: MIT OR Apache-2.0 (30), MIT (17), Apache-2.0 OR MIT (2), Unlicense/MIT (2), MIT AND BSD-3-Clause (1), Unlicense OR MIT (1), Apache-2.0 OR BSL-1.0 (1), MIT/Apache-2.0 (1), Apache-2.0 (1), (MIT OR Apache-2.0) AND Unicode-3.0 (1), Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT (1). Regenerate with `cargo metadata` before each release.

## Requirements

- Record dependencies and their licenses.
- Preserve upstream copyright and license notices.
- Record dataset provenance and redistribution permission.
- Identify logos, screenshots, maps, and media separately.
- Do not assume a dependency's license grants rights to unrelated data.
- Review notices before every release.

Automated dependency inventories may supplement this register but do not
replace manual review of datasets, media, and service integrations.

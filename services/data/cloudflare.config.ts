// `openradio-data`: static-assets-only Worker holding the national FCC licence files that
// `license-data` writes. Deploy with `cf deploy <license-data output dir>` from this directory
// (cf from services/edge). The `openradio` Worker reads it through its DATA service binding.
// Plain object rather than defineConfig, so this folder needs no node_modules of its own.
export default {
  worker: {
    name: "openradio-data",
    compatibilityDate: "2026-12-01",
  },
};

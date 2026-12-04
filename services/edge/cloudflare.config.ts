// Open-Radio Network Worker. Build the Wasm bundle first: `worker-build --release` (writes build/).
// Canonical URLs default to https://openradio.foulfoxhacks.dev (see src/lib.rs, OPENRADIO_BASE_URL).
// DATA is the `openradio-data` static-assets Worker (services/data) that holds national FCC licence
// files; deploy it before this Worker.
import { bindings, defineConfig } from "cf/config";

export default defineConfig({
  worker: {
    name: "openradio",
    compatibilityDate: "2026-12-01",
    entrypoint: "./build/index.js",
    domains: ["openradio.foulfoxhacks.dev"],
    env: {
      DATA: bindings.worker({ worker: "openradio-data" }),
    },
  },
});

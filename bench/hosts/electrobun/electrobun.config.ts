import type { ElectrobunConfig } from "electrobun";

// The page is built by bench/web/build.sh and copied in by build.sh. Its
// preload (src/preload) defines window.benchLog before the page runs.
export default {
  app: {
    name: "Bench",
    identifier: "dev.rngpu.bench.electrobun",
    version: "0.1.0",
  },
  build: {
    mainProcess: "bun",
    bun: {
      entrypoint: "src/bun/index.ts",
    },
    views: {
      preload: {
        entrypoint: "src/preload/index.ts",
      },
    },
    copy: {
      "dist/web": "views/mainview",
    },
    mac: {
      bundleCEF: false,
      bundleWGPU: false,
      // Ship the runnable .app itself, not the self-extracting launcher (see build.sh).
      bundleMode: "expanded",
      createDmg: false,
    },
  },
} satisfies ElectrobunConfig;

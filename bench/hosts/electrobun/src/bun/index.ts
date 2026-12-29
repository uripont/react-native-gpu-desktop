import { BrowserView, BrowserWindow } from "electrobun/main";
import { readFileSync, writeSync } from "node:fs";
import type { BenchRPC } from "../shared/rpc";

// window.benchLog(line), from the preload: the line goes to standard output.
const rpc = BrowserView.defineRPC<BenchRPC>({
  handlers: {
    requests: {},
    messages: {
      benchLog: ({ line }) => {
        // A synchronous write to file descriptor 1 is flushed before it returns.
        writeSync(1, `${line}\n`);
      },
    },
  },
});

// Electrobun 2.0.8 loads a `views://` preload on macOS, but on Linux it injects
// the string itself as the script, so Linux is given the built file's text.
const preload =
  process.platform === "linux"
    ? readFileSync(new URL("../views/preload/index.js", import.meta.url), "utf8")
    : "views://preload/index.js";

new BrowserWindow({
  title: "Bench",
  frame: { width: 800, height: 600 },
  url: "views://mainview/index.html",
  preload,
  rpc,
  // The benchmark window is not resizable, as in the other hosts.
  styleMask: { Resizable: false },
});

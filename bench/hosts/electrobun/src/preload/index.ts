import { Electroview } from "electrobun/view";
import type { BenchRPC } from "../shared/rpc";

// Runs before the page's own script. It defines window.benchLog(line), which
// sends the line to the main process over Electroview's RPC.
const rpc = Electroview.defineRPC<BenchRPC>({
  handlers: { requests: {}, messages: {} },
});
new Electroview({ rpc });

Object.assign(window, {
  benchLog: (line: unknown) => rpc.send.benchLog({ line: String(line) }),
});

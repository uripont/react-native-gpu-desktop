import type { RPCSchema } from "electrobun/view";

// The one message the page sends: window.benchLog(line). Types only.
export type BenchRPC = {
  bun: RPCSchema<{
    requests: {};
    messages: { benchLog: { line: string } };
  }>;
  webview: RPCSchema<{
    requests: {};
    messages: {};
  }>;
};

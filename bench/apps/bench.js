import React, { useEffect } from 'react';

// Wraps an app's root component for the benchmark, on every host. Two frames
// after the app mounts, when its first frame has been drawn, it writes the line
// `bench-ready`. How long two frames take is up to the host.
//
// A host defines globalThis.benchLog(line), which writes a line to standard
// output. Without one, console.log is used.
export default function bench(App) {
  return function Bench() {
    useEffect(() => {
      requestAnimationFrame(() => requestAnimationFrame(() => (globalThis.benchLog ?? console.log)('bench-ready')));
    }, []);
    return <App />;
  };
}

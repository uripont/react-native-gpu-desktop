# The benchmark apps

Every host uses the same four apps from `apps/`. The two static apps use unmodified `App.tsx` files. Use the React Native CLI template for `react-native-template` and Expo's blank TypeScript template for `expo-template`. Only the Expo screen runs, without a full Expo project.

Use toolkit defaults for unspecified details. Open one 800 × 600 logical point window titled `Bench` unless the packager names it after the app. Disable app-driven resizing for the dashboard and stress app.

## The dashboard

Use background `#F4F5F7`, text `#1B1F24` and accent `#3B6FE0`. Arrange these elements from top to bottom with 24 pt padding and 16 pt gaps.

1. **Header.** Show `Dashboard` (24 pt, bold) with a pause toggle on the right labelled `Pause` or, while paused, `Resume`.
2. **Stats.** Place four equal-width white cards in one row with 8 pt corner radii and 12 pt padding. Each 12 pt label sits above a bold 20 pt value. `Events` counts feed events. `Rate` shows events divided by uptime in seconds to one decimal. `Peak` shows the highest meter value as a whole percentage. `Uptime` counts whole seconds since the first frame.
3. **Meter.** Draw a 12 pt high `#DDE1E7` track with 6 pt corner radii. Every frame, use the toolkit's frame callback (`requestAnimationFrame`, a display link or equivalent) to set the accent fill to `(0.5 + 0.5 · sin(t · 2π / 2 s))` of the track width at frame time `t`. Show the whole percentage below.
4. **Feed.** Every second prepend `Event N · HH:MM:SS` (14 pt). Keep the newest 12 rows, white with 6 pt corner radii, 8 pt padding and 4 pt gaps.

Start automatically. At 30 seconds from the first frame, pause exactly as the button would. Stop the meter and feed, show `Resume` and leave the screen unchanged. The runner samples seconds 5 to 25 and 35 to 55 in one launch.

## The stress app

Run these scenes in order for 10 seconds each without input. Name each scene in a bold 20 pt title and fill the remaining space. Update every frame. The loads were chosen before any host was measured and are the same everywhere.

- `views` moves 600 small rounded views with `translateX` and `translateY`.
- `text` changes all 300 numbers in a 25 × 12 grid.
- `scroll` uses `scrollTo` to move a `ScrollView` with 1,000 mounted rows at 3,000 points per second without React updates.
- `layers` moves, rotates and enlarges 60 overlapping translucent 260 × 180 cards with borders, rounded corners and shadows.

Remove the scene at 40 seconds and stay still until closed. The runner samples seconds 2 to 8 per scene and 45 to 55 at rest.

## Output

Provide `globalThis.benchLog(line)` for stdout or use `console.log`. Write markers to stdout or stderr.

- Write `bench-ready` once, two frames after mount. On React hosts, `apps/bench.js` wraps the root and writes it. Startup runs from process spawn to this line.
- At automatic pause, write one line containing `bench-paused frames=<N>`. A prefix such as `[log] ` is allowed. Count meter callbacks since the first frame. Manual toggles print nothing.
- After each scene write `bench-scene <name> frames=<N> ms=<M> p99=<T>`. For seconds 2 to 8 report callback count, elapsed milliseconds and 99th percentile frame time in milliseconds. Callbacks do not guarantee displayed frames.

## Build

Use an optimized release build with no runtime network access. Run `stage.sh <app> <host folder>` to copy the app into the host's `app/` for bundling. Browser hosts package the output of `web/build.sh <app>` instead.

`hosts/<host>/build.sh <app> <out>` must produce `<out>/<host>-<app>.app` on macOS or `<out>/<host>-<app>/` on Linux and Windows. Put `Bench` or `Bench.exe` there or use the toolkit location in `system_linux.py` or `system_windows.py`.

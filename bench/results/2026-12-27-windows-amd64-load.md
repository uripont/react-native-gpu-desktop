# Load during the Windows runs of 2026-12-27

These numbers come from a virtual machine with Windows 11, 4 virtual CPUs and 6 GB of memory, on the
computer the Linux results come from. **It has no GPU**: Windows draws everything with its software renderer, on
the CPU. Compare the hosts with each other here, not with the macOS or Linux tables. A PC with a real GPU will show
less CPU, and other memory.

The machine was quiet. The tables were measured from 20:35 to 22:14 CET. The computer has 16 logical CPUs, and work outside
the virtual machine used 0.1 of them on average (0.1 to 1.6 across 5-second samples). Inside it,
Windows' own services ran at times (last two columns). The hosts take turns, one launch each.

- react-native-gpu-desktop is version 0.1.0.
- Launches that failed and were repeated: none.
- **Startup of the browser-based hosts**: some launches took 1 to 6 seconds although the machine was quiet, which puts
  three medians above a second: tauri's dashboard, electrobun's expo-template and stress. The cause is not known.
- **Memory** is the private bytes of all the app's processes. The software renderer keeps what would be GPU
  memory in the app's own process, so it is already included here for every host. It would not be with a real GPU.
- **CPU** counts processor cycles. Windows' process times, which bench/system_windows.py read before, are charged
  in ticks of 15.6 ms, and were far off in both directions for the browsers.
- **Frames per second**: the virtual display says 64 Hz, and the browsers draw at that rate. react-native-windows calls
  requestAnimationFrame from a timer without waiting for the display, so its count is callbacks, not frames.
- The windows are 800x600 inside, except Electron's (800x652 with its menu bar) and Electrobun's (784x561).

## CPUs used by others

Sampled every 5 seconds.

| App | Time | Mean | Range | Least memory free | Inside the VM, mean | Range |
|---|---|---:|---:|---:|---:|---:|
| dashboard | 20:35 to 21:16 | 0.1 | 0.1 to 1.3 | 13 GB | 0.1 | 0.0 to 1.0 |
| react-native-template | 21:16 to 21:27 | 0.4 | 0.1 to 1.6 | 12 GB | 0.1 | 0.0 to 0.3 |
| expo-template | 21:27 to 21:38 | 0.1 | 0.1 to 1.6 | 11 GB | 0.1 | 0.0 to 0.3 |
| stress | 21:38 to 22:14 | 0.1 | 0.1 to 0.3 | 11 GB | 0.1 | 0.0 to 0.3 |

## Spread of the launches

Lowest to highest over the measured launches. "Others" is the mean of the CPUs used by others while that host had its turns.

| App | Host | Launches | Startup, ms | Frames/s | CPU animating | Others |
|---|---|---:|---:|---:|---:|---:|
| dashboard | electron | 5 | 231 to 1841 | 61 to 64 | 11 to 12% | 0.1 |
| dashboard | tauri | 5 | 399 to 5730 | 64 | 12% | 0.1 |
| dashboard | electrobun | 5 | 449 to 3653 | 64 | 12% | 0.1 |
| dashboard | react-native-windows | 5 | 93 to 109 | 2167 to 2197 | 128% | 0.1 |
| dashboard | react-native-gpui | 5 | 117 to 138 | 32 | 180 to 182% | 0.1 |
| dashboard | react-native-gpu-desktop | 5 | 143 to 157 | 62 to 64 | 71 to 73% | 0.1 |
| dashboard | gpui | 5 | 57 to 87 | 61 | 15 to 16% | 0.1 |
| react-native-template | electron | 5 | 246 to 292 | n/a | n/a | 0.5 |
| react-native-template | tauri | 5 | 388 to 5923 | n/a | n/a | 0.4 |
| react-native-template | electrobun | 5 | 464 to 642 | n/a | n/a | 0.3 |
| react-native-template | react-native-windows | 5 | 112 to 119 | n/a | n/a | 0.3 |
| react-native-template | react-native-gpui | 5 | 123 to 230 | n/a | n/a | 0.5 |
| react-native-template | react-native-gpu-desktop | 5 | 154 to 168 | n/a | n/a | 0.6 |
| expo-template | electron | 5 | 220 to 233 | n/a | n/a | 0.1 |
| expo-template | tauri | 5 | 372 to 1381 | n/a | n/a | 0.2 |
| expo-template | electrobun | 5 | 1217 to 5682 | n/a | n/a | 0.1 |
| expo-template | react-native-windows | 5 | 92 to 98 | n/a | n/a | 0.1 |
| expo-template | react-native-gpui | 5 | 116 to 177 | n/a | n/a | 0.1 |
| expo-template | react-native-gpu-desktop | 5 | 130 to 147 | n/a | n/a | 0.1 |
| stress | electron | 5 | 252 to 503 | n/a | 61 to 65% | 0.1 |
| stress | tauri | 5 | 397 to 2832 | n/a | 66 to 68% | 0.1 |
| stress | electrobun | 5 | 467 to 4638 | n/a | 63 to 68% | 0.1 |
| stress | react-native-windows | 5 | 160 to 171 | n/a | 217% | 0.1 |
| stress | react-native-gpui | 5 | 155 to 452 | n/a | 203 to 205% | 0.1 |
| stress | react-native-gpu-desktop | 5 | 159 to 340 | n/a | 168 to 170% | 0.1 |

The stress app per scene, frames/s and slowest 1%:

| Host | views | views, slowest 1% | text | text, slowest 1% | scroll | scroll, slowest 1% | layers | layers, slowest 1% |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| electron | 64 | 16 ms | 64 | 16 ms | 64 | 16 ms | 33 | 47 ms |
| tauri | 64 | 16 ms | 64 | 16 ms | 64 | 16 ms | 31 to 32 | 47 ms |
| electrobun | 64 | 16 ms | 64 | 16 ms | 64 | 16 ms | 32 to 33 | 47 ms |
| react-native-windows | 64 to 65 | 22 to 24 ms | 72 to 73 | 23 to 24 ms | 662 to 688 | 6 ms | 409 to 419 | 5 to 6 ms |
| react-native-gpui | 32 | 35 to 38 ms | 32 | 38 to 40 ms | 31 to 32 | 46 to 47 ms | 32 | 41 to 43 ms |
| react-native-gpu-desktop | 63 to 64 | 20 to 30 ms | 36 | 46 to 48 ms | 62 to 63 | 30 to 32 ms | 21 to 22 | 63 to 70 ms |

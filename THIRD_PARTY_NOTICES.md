# Third-party notices

This repository is MIT-licensed ([LICENSE](LICENSE)). It also contains, or is derived in part from, the third-party material below. Dependencies that are fetched at build time and not stored here (React Native's C++ sources from npm, Hermes, glog, gflags, Folly, Boost, fmt, double-conversion, and the Rust crates in `package/Cargo.lock`) carry their own licences in their packages.

React and React Native are trademarks of their owners. This project is not affiliated with or endorsed by Meta or the React Foundation.

## Inter (fonts)

The sample web build and the default Linux desktop builds use `package/assets/fonts/Inter-*.ttf`. These files are the Inter typeface, Copyright (c) 2016 The Inter Project Authors (https://github.com/rsms/inter), under the SIL Open Font License 1.1. The license text sits next to the fonts in `OFL.txt` and is packaged with them into built apps.

## fast_float

`package/fabric/third_party/fast_float/fast_float.h` is fast_float version 8.0.2 (per its `FASTFLOAT_VERSION_*` macros), Copyright (c) 2021 The fast_float authors, available under the Apache License 2.0, the MIT License or the Boost Software License 1.0. This repository uses it under the MIT License, whose notice is kept in the file's header.

## react-native-linux (build source list)

The list of React Native C++ sources in `package/fabric/CMakeLists.txt` was adapted from lucid-softworks/react-native-linux (https://github.com/lucid-softworks/react-native-linux), under the following licence:

```
MIT License

Copyright (c) 2026 Lucid Softworks and react-native-linux contributors

Portions of this software are derived from or inspired by Microsoft's
react-native-windows project (https://github.com/microsoft/react-native-windows),
also licensed under the MIT License.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Starter apps and projects in the benchmark

These files in `bench/` come from official templates, with small changes. All are under the MIT License, with the same text as above:

- `bench/apps/react-native-template/`: React Native's starter app, Copyright (c) Meta Platforms, Inc. and affiliates.
- `bench/apps/expo-template/`: Expo's blank starter app, Copyright (c) 2015-present 650 Industries, Inc. (aka Expo).
- `bench/hosts/react-native-windows/windows/`: the `cpp-app` template of react-native-windows, with its icons, Copyright (c) Microsoft Corporation and contributors.
- `bench/hosts/react-native-macos/macos/`: the starter project of react-native-macos, Copyright (c) Meta Platforms, Inc. and affiliates, and Microsoft Corporation.

## Icons, artwork and third-party marks

The triangle-mesh background, the README banner and the screenshots in `docs/media/` were made for this repository and are covered by its MIT licence. Their sources are in `docs/media/brand/`.

The gear-and-atom project mark and app icons (`docs/media/brand/logo.svg`, `icon.svg`, `examples/sample-app/assets/`) were generated for this repository, but the React atom in them is derived from React Native's logo.

The following third-party marks appear in `docs/media/` (in the images made for the README, in a screenshot and in `docs/media/brand/`):

- `docs/media/brand/rust.svg`: the Rust logo, from https://www.rust-lang.org/logos/rust-logo-blk.svg, recoloured for dark backgrounds.
- `docs/media/brand/webgpu.svg`: the WebGPU logo, from https://github.com/gpuweb/gpuweb/blob/main/logo/webgpu-notext.svg, by the W3C GPU for the Web Community Group.
- `docs/media/brand/apple.svg` and `linux.svg`: the Apple logo and Tux, from [Simple Icons](https://github.com/simple-icons/simple-icons) 13.0.0, recoloured for dark backgrounds. `docs/media/brand/windows.svg`: the panes of the Windows logo, drawn for this repository. They only name the systems in the performance image.
- `docs/media/brand/wgpu.png`: the wgpu mark, cropped from https://raw.githubusercontent.com/gfx-rs/wgpu/trunk/logo.png.
- The React atom drawn in the overview image and in the project logo (which the performance image also shows), derived from React Native's logo.
- `docs/media/screenshots/template-react-native.png`: a screenshot of React Native's own app template, which shows its logo.

These marks are trademarks of their owners and are used only to identify the projects they represent. Their use implies no endorsement by those owners. Where the licence of a mark is unknown, it is used to refer to the project.

## Trademarks

Electron, Tauri, GPUI, SwiftUI, React Native for macOS (react-native-macos), react-native-windows, react-native-linux, react-native-gpui, react-native-skia, Flutter, Chromium Embedded Framework (CEF), Deno, Bun, Expo, Hermes, Basalt and the other products named in the docs and benchmark comparisons are trademarks of their respective owners. This project is not affiliated with, sponsored by or endorsed by any of them.

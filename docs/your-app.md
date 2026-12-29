# Your app on the desktop

## What an app needs

Use React Native 0.86 to 0.89 or Expo SDK 57 or 58. CI tests React Native 0.86.2 and 0.89.1. The packager builds Fabric from your app's `react-native` and uses its Metro and Babel settings, with desktop module overrides. Expo supplies Metro defaults if needed. Mobile and web builds stay unchanged.

The packager uses the phone entry unless you add `index.desktop.js` and register the `rngpu` surface there.

```js
import { AppRegistry } from 'react-native';
import App from './App';

AppRegistry.registerComponent('rngpu', () => App);
```

For individual files, add a sibling with a `.desktop.tsx`, `.desktop.ts`, `.desktop.js` or `.desktop.jsx` extension.

## Before the first build

Local builds need Node 24, git and [rustup](https://rustup.rs), which installs the pinned Rust version.

- On a Mac, install [Xcode and the Homebrew packages](getting-started.md#prerequisites-macos).
- On Windows, install Visual Studio with C++ and run `node node_modules/react-native-gpu-desktop/package/tools/setup-windows.mjs` once.
- For Linux, use Docker on Linux or a Mac.

## Starting from an Expo app

```sh
npx create-expo-app@latest my-app --template blank-typescript@sdk-58
cd my-app
npm install --save-dev github:uripont/react-native-gpu-desktop
npx rngpu-start       # run it on the desktop, with live edits
npx rngpu-build-app   # build it for the system you are on, into dist/desktop
```

For an existing Expo or React Native app, skip the first two commands. Build macOS apps on a Mac and Windows apps on Windows. See [live edits](embedding.md#development-loop-with-rngpu-start) and [packaging and signing](embedding.md#packaging).

The stock packager detects optional features from your code and reports omissions. Set [features and window size](configuration.md#desktop-in-an-apps-packagejson) in `package.json` to override defaults.

## What works

| Area | On the desktop |
| --- | --- |
| Components | `View`, `Text`, `Image` (bundled, file, `data:` and `http(s)`; PNG, JPEG, WebP, SVG and GIF, which animates up to a size cap), `ScrollView`, lists, `TextInput`, `Switch`, `ActivityIndicator`, `Modal`, `Pressable` and touchables, `GPUViewport`. `WebView` (`react-native-webview`) is macOS only |
| Styling and layout | Yoga layout, backgrounds, borders (per side; solid, dashed, dotted), radii, shadows, group opacity, 2D transforms, clipping to rounded corners |
| Text | Nested spans, weights, italics, line height, letter spacing, alignment, `numberOfLines` and `ellipsizeMode`, decorations, `fontFamily`, `fontVariant`, `textTransform`, `textShadow*`, `onTextLayout`, `adjustsFontSizeToFit`, `selectable`, baseline alignment. Emoji and missing scripts come from the system's fonts |
| Input | Pointer events, hover, wheel scrolling (also in a multiline `TextInput`), keyboard, input methods (Japanese, Chinese, Korean, dead keys), focus traversal. Text fields have undo, word moves and deletes, and double and triple click selection |
| Networking | `fetch`, `XMLHttpRequest`, `FormData`, `Blob`, `FileReader`, `WebSocket`, over HTTP and TLS. Cookies last as long as the app runs |
| Animation | `Animated`, including `useNativeDriver` |
| JS environment | Hermes, timers, `URL`, `TextEncoder`, promises, `Intl` (see [What is missing](#what-is-missing)) |
| APIs | `Dimensions`, `PixelRatio`, `useWindowDimensions`, `Appearance`, `AppState`, `Linking`, `Alert`, `Share` and `ActionSheetIOS` (drawn in the window), `AccessibilityInfo`, `Keyboard`, `BackHandler`, `Image.getSize` and `prefetch`, `I18nManager`. `StatusBar` and `Vibration` do nothing |
| Storage, files, crypto | `AsyncStorage`, `crypto`, clipboard, runtime fonts, file system, secrets. The Expo and library forms are in [Native libraries](#native-libraries) |
| Desktop exports | `react-native-gpu-desktop/fileDialog` (`openFiles`, `saveFile`) and `react-native-gpu-desktop/keyboard` (`addKeyListener`, for keys of the whole app) |
| Accessibility | `accessible`, role, label, state (all but `busy`) and the props that hide elements, exposed to the OS through AccessKit. Hints, values and custom actions are not |

`Platform.OS` is `'ios'` and `Platform.Version` is an iOS version string, and the bundle resolves `.ios.js` files. Libraries therefore take their iOS JavaScript paths, unless [Native libraries](#native-libraries) says otherwise. Read `systemName` from `DeviceInfo` constants for the actual OS.

## What is missing

- **Desktop features React Native has no API for**: more than one window, menus, tray, drag and drop.
- **`Intl`**: `Intl.Segmenter` and `Intl.DisplayNames` are not there. The other constructors are, but `NumberFormat` throws for `style: 'unit'` and writes the `scientific` and `engineering` notations as `standard`.
- **A lost graphics device**: the app ends when the system resets the GPU, for example while its driver is updated.
- **Styles**: `filter` and `mixBlendMode`.
- **Events**: a `TextInput` sends no `onSelectionChange` or `onContentSizeChange`, and a `ScrollView` no `onScrollBeginDrag`, `onScrollEndDrag` or `onMomentumScrollBegin`.
- **Details**: a field's `onChange` fires when an input method commits its text, not while it composes. `Cmd+Left` and `Cmd+Right` in a ScrollView act as Home and End. The `lineHeight` of a nested `Text` applies per paragraph.

## Native libraries

JavaScript-only libraries work as usual. The desktop has no autolinking or codegen. [Metro overrides](../package/js/metro-overrides.js) select the implementations below. Only the app can supply a [Rust module](embedding.md#native-modules-in-rust).

For missing modules, `TurboModuleRegistry.getEnforcing` throws at import and `get` returns `null`. The host logs missing native views and draws them as plain `View` components with their children.

| Library or Expo module | What works on the desktop | Limits |
| --- | --- | --- |
| `react-native-safe-area-context` | JavaScript with plain views | Insets are zero |
| `react-native-reanimated` 4.5 to 4.7 | Worklets and animated styles on the JavaScript thread; `entering` and layout animations; scroll offset; `measure` | No CSS animations; `exiting` runs only its callback; size changes are not animated |
| `react-native-worklets` | Its JavaScript | Worklets share the paint thread |
| `react-native-gesture-handler` 2 and 3 | Recognition in the library's JavaScript; `Pressable`, `Button`, root view, animated events | Creating an unsupported gesture throws |
| `react-native-screens`, `@react-navigation/native-stack` | Bottom tabs and React Navigation stack headers | SF Symbol and asset tabs show only labels |
| `react-native-svg` | Elements drawn by the host | Only the outermost `<svg>` is laid out and takes touches |
| `react-native-linear-gradient`, `expo-linear-gradient` | Gradients | None |
| `expo-blur`, `expo-glass-effect`, `expo-symbols`, `expo-crypto`, `expo-notifications`, `react-native-keyboard-controller` | Their web versions | A blur is a translucent color, glass a plain view, symbols Material Symbols; no notifications |
| `@react-native-community/netinfo`, `expo-network` | Connectivity polled every 3 seconds | Type is `other` or `none` |
| `react-native-device-info`, `expo-device`, `expo-constants`, `expo-application` | App name, id and version; OS name and version; CPU architecture; a unique id per install | Memory, battery, disk and device name are `unknown`, `-1` or `null` |
| `react-native-localize`, `expo-localization` | Language, region, time zone, separators, calendar | `openAppLanguageSettings` throws |
| `react-native-mmkv` | Web version over the key-value store | None |
| `expo-sqlite` | Databases, statements, blobs and change listeners | No sessions, extensions or libSQL |
| `react-native-keychain`, `expo-secure-store` | OS credential store | Access control and `requireAuthentication` are refused; no biometrics; listing services rejects |
| `expo-file-system` | Paths and file URIs, sync and async calls, copy, move, downloads, uploads | No watching, file handles or free disk space; `md5` is `null` |
| `expo-image` | React Native `Image`, blurhash and thumbhash placeholders, fades | No `contentPosition`, other transitions or SF Symbols |
| `expo-image-picker`, `expo-document-picker`, `react-native-image-picker` | System file dialog, cached copies, optional base64 | Camera launch fails |
| `expo-clipboard` | Text | No images or URLs |
| `expo-linking`, `expo-web-browser`, `expo-font` | Links, system browser, fonts from URIs | The browser reports only `opened` |
| `expo-haptics`, `expo-keep-awake`, `expo-system-ui` | Calls are accepted | No vibration, wake lock or background color |
| `react-native-webview` | macOS WKWebView overlay, `source` (`uri` or `html`), load and navigation events, ref methods | No `baseUrl`, request headers or `injectedJavaScript`. Windows and Linux draw only the background |
| `@react-native-masked-view/masked-view` | Masks its children by `maskElement` | None |
| `@react-native-community/slider` | In-window track and round thumb, props and events | Thumb is a color, not an image |
| `react-native-pager-view` | Horizontal, vertical and right-to-left pages; swipes with the pointer | None |
| `@react-native-picker/picker` | Click to open, arrow keys, letters, Enter | In-window list only |
| `@react-native-community/datetimepicker` | Inline, spinner, default and compact pickers; the Android dialog | Drawn in the window |

**Not supported:** Skia, Lottie, maps, camera, video, audio, push notifications, `react-native-fs` and `react-native-view-shot`.

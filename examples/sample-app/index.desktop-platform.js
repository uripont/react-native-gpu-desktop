// What the desktop host provides beyond drawing, checked from JavaScript:
// networking, blobs, WebSocket, images from a server, the device APIs, refs and a
// native module of the app's own.
// dev/platform-check.mjs runs it headless against a server of its own.
//
// The last image is only answered once the results have been posted, and a
// headless run waits for its images: that keeps the app alive until then.
import React from 'react';
import {
  AccessibilityInfo,
  Animated,
  Appearance,
  AppRegistry,
  AppState,
  Dimensions,
  I18nManager,
  Image,
  Linking,
  NativeEventEmitter,
  PixelRatio,
  Platform,
  ScrollView,
  Settings,
  Text,
  TextInput,
  TurboModuleRegistry,
  Vibration,
  View,
} from 'react-native';
import { addKeyListener } from 'react-native-gpu-desktop/keyboard';

const ORIGIN = 'http://127.0.0.1:18642';

function assert(condition, message) {
  if (!condition) throw new Error(message);
}

function same(actual, expected) {
  const [a, b] = [actual, expected].map(value => JSON.stringify(value));
  assert(a === b, `got ${a}, expected ${b}`);
}

async function rejects(promise, pattern) {
  const message = await promise.then(
    () => 'no error',
    error => String(error.message ?? error),
  );
  assert(pattern.test(message), `got ${message}, expected ${pattern}`);
}

function request(path, { method = 'GET', type = '', body, prepare } = {}) {
  return new Promise((resolve, reject) => {
    const xhr = new XMLHttpRequest();
    xhr.open(method, ORIGIN + path);
    xhr.responseType = type;
    xhr.onload = () => resolve(xhr);
    xhr.onerror = () => reject(new Error('network error'));
    xhr.ontimeout = () => reject(new Error('timeout'));
    xhr.onabort = () => reject(new Error('aborted'));
    if (prepare) prepare(xhr);
    xhr.send(body);
  });
}

function socket(path, protocols) {
  const ws = new WebSocket(ORIGIN.replace('http', 'ws') + path, protocols);
  const queue = [];
  let wake = null;
  const push = event => {
    queue.push(event);
    if (wake) wake();
  };
  ws.onopen = () => push({ type: 'open' });
  ws.onmessage = event => push({ type: 'message', data: event.data });
  ws.onclose = event => push({ type: 'close', code: event.code, reason: event.reason });
  const next = async () => {
    while (queue.length === 0) await new Promise(resolve => (wake = resolve));
    return queue.shift();
  };
  return { ws, next };
}

const loads = {};
const settledLoads = [];
// Resolves with the events of the named image once its load has ended.
const expectLoad = name =>
  new Promise(resolve => {
    const check = () => {
      if (loads[name]?.includes('loadEnd')) resolve(loads[name]);
      else settledLoads.push(check);
    };
    check();
  });
function loadHandlers(name) {
  const add = what => {
    (loads[name] ??= []).push(what);
    settledLoads.splice(0).forEach(check => check());
  };
  return {
    onLoadStart: () => add('loadStart'),
    onLoad: event => add(`load ${event.nativeEvent.source.width}x${event.nativeEvent.source.height}`),
    onError: () => add('error'),
    onLoadEnd: () => add('loadEnd'),
  };
}

const checks = {
  async 'fetch reads JSON, status and headers'() {
    const response = await fetch(`${ORIGIN}/echo?q=1`, { headers: { 'X-Mine': 'sí'.length.toString() } });
    const json = await response.json();
    same([response.status, response.ok, response.headers.get('x-served-by')], [200, true, 'platform-check']);
    same([json.method, json.url, json.headers['x-mine']], ['GET', '/echo?q=1', '2']);
  },
  async 'fetch decodes UTF-8 text'() {
    same(await (await fetch(`${ORIGIN}/text`)).text(), 'día 😀 日本');
  },
  async 'fetch posts a body, and an error status is not an exception'() {
    const response = await fetch(`${ORIGIN}/echo`, { method: 'POST', body: JSON.stringify({ a: 'ñ' }) });
    same((await response.json()).body, '{"a":"ñ"}');
    const missing = await fetch(`${ORIGIN}/missing`);
    same([missing.status, missing.ok], [404, false]);
  },
  async 'fetch rejects when nobody listens'() {
    await rejects(fetch('http://127.0.0.1:9/'), /Network request failed/);
  },
  async 'a space in a URL is escaped'() {
    same((await (await fetch(`${ORIGIN}/echo?q=a b`)).json()).url, '/echo?q=a%20b');
  },
  async 'a malformed URL is an error event, not an exception'() {
    const xhr = new XMLHttpRequest();
    const failed = new Promise(resolve => (xhr.onerror = resolve));
    xhr.open('GET', 'http://[bad');
    xhr.send();
    await failed;
  },
  async 'fetch follows redirects'() {
    const response = await fetch(`${ORIGIN}/redirect`);
    same([response.status, response.url], [200, `${ORIGIN}/text`]);
  },
  async 'cookies are kept between requests'() {
    await fetch(`${ORIGIN}/set-cookie`);
    same((await (await fetch(`${ORIGIN}/echo`)).json()).headers.cookie, 'seen=yes');
  },
  async 'form data is sent as multipart'() {
    const form = new FormData();
    form.append('name', 'Åse');
    form.append('file', new Blob(['contents'], { type: 'text/plain' }));
    const { headers, body } = await (await fetch(`${ORIGIN}/echo`, { method: 'POST', body: form })).json();
    assert(/^multipart\/form-data; boundary=/.test(headers['content-type']), headers['content-type']);
    assert(body.includes('name="name"\r\n\r\nÅse\r\n') && body.includes('contents'), body);
  },
  async 'XMLHttpRequest reads an ArrayBuffer'() {
    const xhr = await request('/bytes', { type: 'arraybuffer' });
    same(Array.from(new Uint8Array(xhr.response)), [0, 1, 254, 255]);
  },
  async 'XMLHttpRequest streams text with progress'() {
    const seen = [];
    await request('/slow', { prepare: xhr => (xhr.onprogress = () => seen.push(xhr.responseText)) });
    assert(seen.length >= 2 && seen[0] === 'one ' && seen.at(-1) === 'one two', JSON.stringify(seen));
  },
  async 'XMLHttpRequest times out and aborts'() {
    await rejects(request('/never', { prepare: xhr => (xhr.timeout = 100) }), /timeout/);
    await rejects(request('/never', { prepare: xhr => setTimeout(() => xhr.abort(), 50) }), /aborted/);
    const controller = new AbortController();
    setTimeout(() => controller.abort(), 50);
    await rejects(fetch(`${ORIGIN}/never`, { signal: controller.signal }), /[Aa]bort/);
  },
  async 'blobs slice, read back and download'() {
    const blob = new Blob(['héllo ', new Blob(['wörld'])], { type: 'text/plain' });
    const read = (value, how) =>
      new Promise((resolve, reject) => {
        const reader = new FileReader();
        reader.onload = () => resolve(reader.result);
        reader.onerror = () => reject(reader.error);
        reader[how](value);
      });
    same([blob.size, await read(blob, 'readAsText')], [13, 'héllo wörld']);
    same(await read(blob.slice(0, 1, 'text/plain'), 'readAsDataURL'), 'data:text/plain;base64,aA==');
    const download = await (await fetch(`${ORIGIN}/bytes`)).blob();
    same([download.size, await read(download, 'readAsDataURL')], [4, 'data:application/octet-stream;base64,AAH+/w==']);
  },
  async 'WebSocket echoes text and binary, then closes'() {
    const { ws, next } = socket('/socket', ['chat']);
    same(await next(), { type: 'open' });
    same(ws.protocol, 'chat');
    ws.send('hé');
    same(await next(), { type: 'message', data: 'hé' });
    ws.binaryType = 'arraybuffer';
    ws.send(new Uint8Array([1, 2, 255]));
    const reply = (await next()).data;
    same(Array.from(new Uint8Array(reply)), [1, 2, 255]);
    ws.close(4000, 'done');
    same(await next(), { type: 'close', code: 4000, reason: 'done' });
  },
  async 'WebSocket reports a close by the server and a failure'() {
    const { next } = socket('/hang-up');
    await next();
    same(await next(), { type: 'close', code: 4001, reason: 'go away' });
    const refused = socket('/not-a-socket');
    same((await refused.next()).type, 'close');
  },
  async 'Image.getSize and prefetch reach the server'() {
    same(await Image.prefetch(`${ORIGIN}/image.png`), true);
    const size = await new Promise((resolve, reject) =>
      Image.getSize(`${ORIGIN}/image.png`, (w, h) => resolve([w, h]), reject),
    );
    same(size, [48, 48]);
    same(await Image.queryCache([`${ORIGIN}/image.png`, 'x']), { [`${ORIGIN}/image.png`]: 'memory' });
    await rejects(Image.prefetch(`${ORIGIN}/missing.png`), /404/);
  },
  async 'Image reports its load and its error'() {
    same(await expectLoad('good'), ['loadStart', 'load 48x48', 'loadEnd']);
    same(await expectLoad('bad'), ['loadStart', 'error', 'loadEnd']);
  },
  async 'Image headers reach the server, and another set of headers is another image'() {
    const url = `${ORIGIN}/needs-header.png`;
    const sized = headers =>
      new Promise((resolve, reject) => Image.getSizeWithHeaders(url, headers, (w, h) => resolve([w, h]), reject));
    await rejects(sized({}), /403/);
    same(await sized({ 'x-platform-check': 'sent' }), [48, 48]);
    await rejects(sized({}), /403/);
    same(await expectLoad('header'), ['loadStart', 'load 48x48', 'loadEnd']);
  },
  async 'device modules answer'() {
    const window = Dimensions.get('window');
    same([window.width, window.height, PixelRatio.get()], [400, 300, 2]);
    assert(Platform.OS && Platform.constants.reactNativeVersion.minor > 0, 'no React Native version');
    // Libraries compare it with versions of iOS.
    assert(Platform.OS === 'ios' && Number.parseInt(Platform.Version, 10) >= 16, `iOS ${Platform.Version}`);
    same([AppState.currentState, I18nManager.isRTL], ['active', false]);
    same(await AccessibilityInfo.isReduceMotionEnabled(), false);
    Vibration.vibrate();
  },
  async 'Appearance follows an override'() {
    same(Appearance.getColorScheme(), 'light');
    const changed = new Promise(resolve => Appearance.addChangeListener(resolve));
    Appearance.setColorScheme('dark');
    same([(await changed).colorScheme, Appearance.getColorScheme()], ['dark', 'dark']);
    Appearance.setColorScheme('unspecified');
  },
  // The same text on every system: none of it comes from the system's own ICU.
  async 'Intl formats numbers, dates and lists for a language'() {
    const date = new Date(Date.UTC(2026, 0, 5, 17, 4));
    const on = (locale, options) => new Intl.DateTimeFormat(locale, { timeZone: 'Asia/Tokyo', ...options }).format(date);
    same(
      [on('en-US'), on('de', { dateStyle: 'long' }), on('en-US', { timeStyle: 'short' })],
      ['1/6/2026', '6. Januar 2026', '2:04\u202fAM'],
    );
    same(
      [(1234567.891).toLocaleString('de'), new Intl.NumberFormat('en', { style: 'currency', currency: 'EUR' }).format(5)],
      ['1.234.567,891', '€5.00'],
    );
    same(new Intl.PluralRules('pl').select(3), 'few');
    same(new Intl.ListFormat('es').format(['a', 'b', 'c']), 'a, b y c');
    same(new Intl.RelativeTimeFormat('en', { numeric: 'auto' }).format(-1, 'day'), 'yesterday');
  },
  async 'strings sort, change case and normalise as Unicode says'() {
    same(['z', 'ä', 'a', 'Z'].sort(new Intl.Collator('de').compare), ['a', 'ä', 'z', 'Z']);
    same(['z', 'ä', 'a'].sort(new Intl.Collator('sv').compare), ['a', 'z', 'ä']);
    same(['a'.localeCompare('b'), 'é'.localeCompare('e\u0301')], [-1, 0]);
    same(['straße'.toUpperCase(), 'ΟΔΟΣ'.toLowerCase()], ['STRASSE', 'οδος']);
    same(['e\u0301'.normalize('NFC').length, 'ﬁ'.normalize('NFKC')], [1, 'fi']);
  },
  async 'Linking knows the URL that opened the app and refuses what is not one'() {
    // dev/platform-check.mjs starts the app with it.
    same(await Linking.getInitialURL(), 'rngpu-sample://hello?from=check');
    same([await Linking.canOpenURL('https://example.com'), await Linking.canOpenURL('/bin/ls')], [true, false]);
    await rejects(Linking.openURL('file:///bin/ls'), /not a URL/);
  },
  // The box is 30 below the top of content that is scrolled by 20.
  async 'a ref knows its place on screen and its parents'() {
    const [scroller, content, box] = [scrollerRef, contentRef, boxRef].map(ref => ref.current);
    const scrolled = new Promise(resolve => (onScrolled = resolve));
    scroller.scrollTo({ y: 20, animated: false });
    await scrolled;
    const { x, y, width, height } = box.getBoundingClientRect();
    same([x, y, width, height], [10, 10, 50, 40]);
    same(await new Promise(resolve => box.measureInWindow((...rect) => resolve(rect))), [x, y, width, height]);
    same([box.parentElement === content, content.contains(box), box.contains(content)], [true, true, false]);
  },
  async 'a ScrollView opens at its contentOffset'() {
    same(offsetRef.current.getBoundingClientRect().y - offsetScrollerRef.current.getBoundingClientRect().y, 10);
  },
  async 'the native driver animates percentages'() {
    const { finished } = await new Promise(resolve => {
      Animated.timing(slide, { toValue: 1, duration: 100, useNativeDriver: true }).start(resolve);
    });
    same(finished, true);
  },
  async 'a view stands on the baseline of its text, which reports its lines'() {
    const lines = await textLines;
    same(lines.map(line => line.text).join(''), 'A view \u{FFFC} inside words that wrap');
    assert(lines.length > 1, 'the text did not wrap');
    const [text, view] = [textRef, inlineRef].map(ref => ref.current.getBoundingClientRect());
    // React Native rounds the size of a view in a text up to the next pixel.
    same([view.width, view.height].map(Math.floor), [30, 40]);
    assert(view.x > text.x, `the view is at ${view.x}`);
    assert(Math.abs(view.bottom - text.y - lines[0].ascender) < 1, `bottom ${view.bottom}, ascender ${lines[0].ascender}`);
    assert(Math.abs(lines[1].y - lines[0].height) < 1 && lines[0].height > 40, 'the line is not as tall as the view');
  },
  async 'texts of two sizes line up on their baseline'() {
    const [large, small] = [largeRef, smallRef].map(ref => ref.current.getBoundingClientRect());
    assert(small.y > large.y + 10 && small.bottom < large.bottom, `${small.y} beside ${large.y}`);
  },
  async 'a text that fits its box shrinks to one line'() {
    const [line] = await fittedLines;
    const fitted = fittedRef.current.getBoundingClientRect();
    same(line.text, 'Too long for this box');
    assert(line.width <= 150 && line.width > 130, `the line is ${line.width} wide`);
    assert(fitted.height < 40 && fitted.height >= line.height, `the box is ${fitted.height} tall`);
  },
  async 'timers of one moment fire in the order they were set'() {
    const fired = [];
    await new Promise(resolve => {
      for (let i = 0; i < 50; i++) setTimeout(() => fired.push(i), 0);
      setTimeout(resolve, 20);
    });
    same(fired, [...Array(50).keys()]);
  },
  async 'a field that loses focus ends its editing'() {
    const events = [];
    onFieldEvent = event => events.push(event);
    fieldRef.current.focus();
    await new Promise(resolve => setTimeout(resolve, 50));
    fieldRef.current.blur();
    await new Promise(resolve => setTimeout(resolve, 50));
    same(events, ['focus', 'end draft', 'blur']);
  },
  async 'performance has one clock with animation frames'() {
    performance.mark('start');
    const frame = await new Promise(resolve => requestAnimationFrame(resolve));
    const { duration } = performance.measure('frame', 'start');
    assert(duration > 0 && Math.abs(performance.now() - frame) < 1000, `frame at ${frame}, now ${performance.now()}`);
  },
  // As @react-native-async-storage, @react-native-clipboard and the like call
  // them. A headless run keeps everything to itself.
  async 'storage, secrets, settings and the clipboard keep what they are given'() {
    const storage = TurboModuleRegistry.getEnforcing('RNCAsyncStorage');
    const call = (method, ...args) =>
      new Promise((resolve, reject) =>
        storage[method](...args, (errors, result) => (errors ? reject(new Error(errors[0].message)) : resolve(result))),
      );
    await call('multiSet', [['user', '{"name":"Åse"}'], ['old', '1']]);
    await call('multiMerge', [['user', '{"age":3}']]);
    await call('multiRemove', ['old']);
    same(await call('multiGet', ['user', 'old']), [['user', '{"age":3,"name":"Åse"}'], ['old', null]]);
    same(await call('getAllKeys'), ['user']);
    Settings.set({ volume: 3 });
    same(Settings.get('volume'), 3);
    const secrets = TurboModuleRegistry.getEnforcing('RNGPUSecrets');
    secrets.set('service', 'token', 'día 😀');
    same([secrets.get('service', 'token'), secrets.get('other', 'token')], ['día 😀', undefined]);
    secrets.remove('service', 'token');
    same(secrets.get('service', 'token'), undefined);
    const clipboard = TurboModuleRegistry.getEnforcing('RNCClipboard');
    clipboard.setString('día 😀');
    same([await clipboard.getString(), await clipboard.hasURL()], ['día 😀', false]);
  },
  // desktop/src/primes.rs: only the sample's own binary has it.
  async 'a native module of the app answers, throws, resolves and emits'() {
    const Primes = TurboModuleRegistry.getEnforcing('Primes');
    same([Primes.getConstants().smallest, Primes.isPrime(97), Primes.isPrime(91)], [2, true, false]);
    let thrown;
    try {
      Primes.isPrime('97');
    } catch (error) {
      thrown = error.message;
    }
    assert(/whole number/.test(thrown), `threw ${thrown}`);
    const progress = [];
    const subscription = new NativeEventEmitter(Primes).addListener('primesProgress', event => progress.push(event.done));
    same(await Primes.count(1000), 168);
    subscription.remove();
    same(progress, [1, 2, 3, 4]);
    await rejects(Primes.count(-1), /whole number/);
  },
};

// Shift+K is pressed once the checks have ended (dev/platform-check.mjs).
addKeyListener('keyDown', ({ nativeEvent: { key, shiftKey, ctrlKey } }) => {
  fetch(`${ORIGIN}/key`, { method: 'POST', body: JSON.stringify([key, shiftKey, ctrlKey]) });
});

async function run() {
  const results = [];
  for (const [name, check] of Object.entries(checks)) {
    const late = new Promise((_, reject) => setTimeout(() => reject(new Error('took over 5s')), 5000));
    const error = await Promise.race([check(), late]).then(
      () => null,
      e => String(e.stack ?? e),
    );
    results.push({ name, error });
  }
  await fetch(`${ORIGIN}/results`, { method: 'POST', body: JSON.stringify(results) });
}

const SIZE = { width: 48, height: 48 };
const scrollerRef = React.createRef();
const contentRef = React.createRef();
const boxRef = React.createRef();
let onScrolled = () => {};
const offsetScrollerRef = React.createRef();
const offsetRef = React.createRef();
const slide = new Animated.Value(0);
const translateX = slide.interpolate({ inputRange: [0, 1], outputRange: ['0%', '50%'] });
const fieldRef = React.createRef();
let onFieldEvent = () => {};
const textRef = React.createRef();
const inlineRef = React.createRef();
const largeRef = React.createRef();
const smallRef = React.createRef();
const fittedRef = React.createRef();
// The lines a text reports, and the handler that hears of them.
function reportedLines() {
  let onTextLayout;
  const lines = new Promise(resolve => (onTextLayout = event => resolve(event.nativeEvent.lines)));
  return [lines, onTextLayout];
}
const [textLines, onTextLayout] = reportedLines();
const [fittedLines, onFittedLayout] = reportedLines();

function PlatformCheck() {
  React.useEffect(() => {
    run();
  }, []);
  return (
    <View>
      <ScrollView ref={scrollerRef} style={{ height: 100 }} onScroll={() => onScrolled()}>
        <View ref={contentRef} style={{ height: 300, paddingTop: 30, paddingLeft: 10 }}>
          <View ref={boxRef} style={{ width: 50, height: 40 }} />
        </View>
      </ScrollView>
      <ScrollView ref={offsetScrollerRef} style={{ height: 50 }} contentOffset={{ x: 0, y: 40 }}>
        <View style={{ height: 300, paddingTop: 50 }}>
          <View ref={offsetRef} style={{ height: 20 }} />
        </View>
      </ScrollView>
      <Animated.View style={{ width: 200, height: 10, backgroundColor: 'red', transform: [{ translateX }, { translateY: '10%' }] }} />
      <TextInput
        ref={fieldRef}
        defaultValue="draft"
        onFocus={() => onFieldEvent('focus')}
        onEndEditing={event => onFieldEvent(`end ${event.nativeEvent.text}`)}
        onBlur={() => onFieldEvent('blur')}
      />
      <Text ref={textRef} style={{ width: 120 }} onTextLayout={onTextLayout}>
        A view <View ref={inlineRef} style={{ width: 30, height: 40 }} /> inside words that wrap
      </Text>
      <View style={{ flexDirection: 'row', alignItems: 'baseline' }}>
        <Text ref={largeRef} style={{ fontSize: 36 }}>42</Text>
        <Text ref={smallRef}>small</Text>
      </View>
      <Text
        ref={fittedRef}
        style={{ width: 150, fontSize: 40 }}
        numberOfLines={1}
        adjustsFontSizeToFit
        onTextLayout={onFittedLayout}
      >
        Too long for this box
      </Text>
      <Image source={{ uri: `${ORIGIN}/loads.png` }} style={SIZE} {...loadHandlers('good')} />
      <Image source={{ uri: `${ORIGIN}/fails.png` }} style={SIZE} {...loadHandlers('bad')} />
      <Image
        source={{ uri: `${ORIGIN}/needs-header.png`, headers: { 'x-platform-check': 'sent' } }}
        style={SIZE}
        {...loadHandlers('header')}
      />
      <Image source={{ uri: `${ORIGIN}/after-results.png` }} style={SIZE} />
    </View>
  );
}

AppRegistry.registerComponent('rngpu', () => PlatformCheck);

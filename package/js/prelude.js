// Host prelude, evaluated BEFORE the Metro bundle (so before RN's
// InitializeCore). In bridgeless mode React Native contracts the
// embedder to install these primitives natively: timers, rAF, and a few
// embedder globals. Written hermesc-safe (no dependence on transforms).
(function () {
  'use strict';
  var host = globalThis.__host;

  // A development shell compiles each update that Fast Refresh sends (what
  // metro-runtime's HMRClient calls this global for) and evaluates it.
  if (host.evalSource) globalThis.globalEvalWithSourceUrl = host.evalSource;

  function fmt(args) {
    var out = [];
    for (var i = 0; i < args.length; i++) {
      var a = args[i];
      if (typeof a === 'string') {
        out.push(a);
      } else {
        try {
          out.push(JSON.stringify(a));
        } catch (e) {
          out.push(String(a));
        }
      }
    }
    return out.join(' ');
  }
  globalThis.console = {
    log: function () { host.print('[log] ' + fmt(arguments)); },
    warn: function () { host.print('[warn] ' + fmt(arguments)); },
    error: function () { host.print('[error] ' + fmt(arguments)); },
    info: function () { host.print('[info] ' + fmt(arguments)); },
    debug: function () {},
    trace: function () {},
  };
  // RN's prod console reporter also writes here when present.
  globalThis.nativeLoggingHook = function (message, level) {
    host.print('[native ' + level + '] ' + message);
  };

  var nextTimerId = 1;
  var timers = new Map();
  globalThis.setTimeout = function (fn, ms) {
    var args = Array.prototype.slice.call(arguments, 2);
    var id = nextTimerId++;
    timers.set(id, { fn: fn, args: args, repeat: null });
    host.scheduleTimer(id, Math.max(0, ms | 0));
    return id;
  };
  globalThis.setInterval = function (fn, ms) {
    var args = Array.prototype.slice.call(arguments, 2);
    var id = nextTimerId++;
    timers.set(id, { fn: fn, args: args, repeat: Math.max(1, ms | 0) });
    host.scheduleTimer(id, Math.max(1, ms | 0));
    return id;
  };
  globalThis.clearTimeout = globalThis.clearInterval = function (id) {
    if (timers.delete(id)) host.cancelTimer(id);
  };

  // RN replaces the globals during its setup; the modules below keep
  // these.
  var setTimer = globalThis.setTimeout;
  var clearTimer = globalThis.clearTimeout;

  function reportException(data) {
    // For a render error the message ends with the component stack.
    var lines = ['[exception] ' + (data && data.message)];
    ((data && data.stack) || []).forEach(function (frame) {
      lines.push('    at ' + (frame.methodName || '<anonymous>') + ' (' + frame.file +
        ':' + frame.lineNumber + ':' + frame.column + ')');
    });
    host.print(lines.join('\n'));
  }

  // rAF callbacks by id. `rafBatch` is the set a frame is currently
  // running, so a callback can cancel a later one of the same frame.
  var nextRafId = 1;
  var rafCallbacks = new Map();
  var rafBatch = null;
  globalThis.requestAnimationFrame = function (fn) {
    var id = nextRafId++;
    rafCallbacks.set(id, fn);
    host.requestFrame();
    return id;
  };
  globalThis.cancelAnimationFrame = function (id) {
    if (!rafCallbacks.delete(id) && rafBatch) rafBatch.delete(id);
  };

  // What UIManager.getViewManagerConfig reads: there are no legacy view
  // managers. Without these it logs an error when a library asks.
  globalThis.RN$LegacyInterop_UIManager_getConstants = function () { return {}; };
  globalThis.RN$LegacyInterop_UIManager_getConstantsForViewManager = function () {};

  // Bridgeless embedder globals RN's JS expects (normally installed by
  // ReactInstance C++): callable-module registry and the legacy
  // NativeModules proxy, both routed through the TurboModule seam.
  var callableModules = new Map();
  globalThis.RN$registerCallableModule = function (name, factory) {
    callableModules.set(name, factory);
  };
  globalThis.RN$unregisterCallableModule = function (name) {
    callableModules.delete(name);
  };
  // Native -> JS: call a method on a registered callable module (the
  // host emits RCTDeviceEventEmitter events this way).
  globalThis.__rngpuCallModule = function (name, method) {
    var factory = callableModules.get(name);
    if (!factory) return;
    var module = factory();
    if (!module || typeof module[method] !== 'function') return;
    return module[method].apply(module, Array.prototype.slice.call(arguments, 2));
  };
  globalThis.nativeModuleProxy = new Proxy({}, {
    get: function (_t, name) {
      return typeof name === 'string' ? globalThis.__turboModuleProxy(name) : undefined;
    },
  });

  // Modules written in Rust (package/shell/src/native). Arguments and
  // results cross as JSON; a promise method is answered later, through
  // __rngpu.settle.
  var nextPromiseId = 1;
  var promises = new Map();
  function rustModule(name) {
    var description = host.nativeModule(name);
    if (description === undefined) return null;
    description = JSON.parse(description);
    var module = {
      getConstants: function () { return description.constants; },
      // Events reach every listener of RCTDeviceEventEmitter; a module
      // does not need to know who listens.
      addListener: function () {},
      removeListeners: function () {},
    };
    description.methods.forEach(function (method) {
      module[method] = function () {
        var args = JSON.stringify(Array.prototype.slice.call(arguments));
        var result = host.nativeCall(name, method, args, 0);
        return result === undefined ? undefined : JSON.parse(result);
      };
    });
    description.promises.forEach(function (method) {
      module[method] = function () {
        var args = JSON.stringify(Array.prototype.slice.call(arguments));
        return new Promise(function (resolve, reject) {
          var id = nextPromiseId++;
          promises.set(id, { resolve: resolve, reject: reject });
          host.nativeCall(name, method, args, id);
        });
      };
    });
    // A callback among the arguments receives the results.
    description.callbacks.forEach(function (method) {
      module[method] = function () {
        var args = Array.prototype.slice.call(arguments);
        var at = args.findIndex(function (arg) { return typeof arg === 'function'; });
        var callback = at < 0 ? null : args[at];
        var values = JSON.stringify(at < 0 ? args : args.slice(0, at));
        var results = JSON.parse(host.nativeCall(name, method, values, 0));
        if (callback) callback.apply(null, results);
      };
    });
    return module;
  }

  // Tells the blob store when JavaScript has dropped a blob (BlobManager).
  globalThis.__blobCollectorProvider = host.blobCollector;

  // What __turboModuleProxy answers for every module but the C++ core's.
  var modules = new Map();
  globalThis.__rngpuModule = function (name) {
    if (!modules.has(name)) modules.set(name, rustModule(name) || jsModules[name] || null);
    return modules.get(name);
  };
  // The C++ NativeAnimated takes numbers only and ends the app at a string
  // such as '50%', which iOS animates. Here a percentage becomes a number, and
  // the transform that uses it is named translateXPercent or
  // translateYPercent, which the shell measures against the view.
  var percentNodes = new Set();
  var isPercent = function (value) { return typeof value === 'string' && value.endsWith('%'); };
  var numberOf = function (value) { return typeof value === 'string' ? parseFloat(value) || 0 : value; };
  function numericConfig(tag, config) {
    if (config.type === 'interpolation' && !config.outputType) {
      if (config.outputRange.some(isPercent)) percentNodes.add(tag);
      return Object.assign({}, config, { outputRange: config.outputRange.map(numberOf) });
    }
    if (config.type === 'transform') {
      return Object.assign({}, config, {
        transforms: config.transforms.map(function (entry) {
          var animated = entry.type === 'animated';
          var percent = animated ? percentNodes.has(entry.nodeTag) : isPercent(entry.value);
          return Object.assign({}, entry, percent && { property: entry.property + 'Percent' },
            !animated && { value: numberOf(entry.value) });
        }),
      });
    }
    return config;
  }
  globalThis.__rngpuAnimated = function (module) {
    var own = {
      createAnimatedNode: function (tag, config) { module.createAnimatedNode(tag, numericConfig(tag, config)); },
      dropAnimatedNode: function (tag) {
        percentNodes.delete(tag);
        module.dropAnimatedNode(tag);
      },
    };
    return new Proxy(own, { get: function (_t, name) { return own[name] || module[name]; } });
  };
  // For a library that takes its native module from NativeModules in more
  // than one file. One the app has in Rust comes first.
  globalThis.__rngpuProvideModule = function (name, module) {
    jsModules[name] = module;
    if (!modules.get(name)) modules.delete(name);
  };

  // The part of the Web Crypto API that libraries expect: random values,
  // UUIDs and digests.
  function bytesOf(data) {
    return ArrayBuffer.isView(data)
      ? new Uint8Array(data.buffer, data.byteOffset, data.byteLength)
      : new Uint8Array(data);
  }
  function toBase64(bytes) {
    var text = '';
    for (var i = 0; i < bytes.length; i += 8192) {
      text += String.fromCharCode.apply(null, bytes.subarray(i, i + 8192));
    }
    return btoa(text);
  }
  function fromBase64(base64, bytes) {
    var text = atob(base64);
    bytes = bytes || new Uint8Array(text.length);
    for (var i = 0; i < text.length; i++) bytes[i] = text.charCodeAt(i);
    return bytes;
  }
  function native() { return globalThis.__rngpuModule('RNGPUCrypto'); }
  globalThis.crypto = {
    getRandomValues: function (array) {
      if (!ArrayBuffer.isView(array)) throw new TypeError('getRandomValues() takes a typed array');
      fromBase64(native().randomBytes(array.byteLength), bytesOf(array));
      return array;
    },
    randomUUID: function () {
      var bytes = globalThis.crypto.getRandomValues(new Uint8Array(16));
      bytes[6] = (bytes[6] & 0x0f) | 0x40;
      bytes[8] = (bytes[8] & 0x3f) | 0x80;
      var hex = Array.from(bytes, function (byte) { return (byte + 256).toString(16).slice(1); }).join('');
      return hex.replace(/^(.{8})(.{4})(.{4})(.{4})/, '$1-$2-$3-$4-');
    },
    subtle: {
      digest: function (algorithm, data) {
        return new Promise(function (resolve) {
          var name = String(algorithm.name || algorithm).toUpperCase();
          resolve(fromBase64(native().digest(name, toBase64(bytesOf(data)))).buffer);
        });
      },
    },
  };

  // The accessibility settings AccessibilityInfo asks for. None is read
  // from the system yet, so each reports off.
  var accessibilityManager = {
    setAccessibilityContentSizeMultipliers: function () {},
    setAccessibilityFocus: function () {},
    announceForAccessibility: function () {},
    announceForAccessibilityWithOptions: function () {},
    addListener: function () {},
    removeListeners: function () {},
  };
  ['BoldText', 'Grayscale', 'InvertColors', 'ReduceMotion', 'DarkerSystemColors',
    'PrefersCrossFadeTransitions', 'ReduceTransparency', 'VoiceOver'].forEach(function (setting) {
    accessibilityManager['getCurrent' + setting + 'State'] = function (success) { success(false); };
  });

  // A development shell has the RNGPUDev module, which ends the process so
  // that tools/start.mjs starts the app again; a release one does nothing.
  function reloadApp() {
    var dev = globalThis.__rngpuModule('RNGPUDev');
    if (dev) dev.reload();
  }

  // Modules that need nothing from the host.
  var jsModules = {
    AccessibilityManager: accessibilityManager,
    // No desktop vibrates.
    Vibration: {
      getConstants: function () { return {}; },
      vibrate: function () {},
      vibrateByPattern: function () {},
      cancel: function () {},
    },
    // Flags answer false (upstream defaults) unless listed here;
    // methods are generated on demand so new flags never break the
    // lookup. Hover: Pressability only wires onHoverIn/Out through
    // W3C pointer events (which this host dispatches) when this flag
    // is on, since the Metro platform resolves as ios.
    NativeReactNativeFeatureFlagsCxx: new Proxy({}, {
      get: function (_t, prop) {
        if (typeof prop !== 'string') return undefined;
        // cxxNativeAnimatedEnabled routes useNativeDriver to the host's
        // C++ NativeAnimated (module name NativeAnimatedModule), and
        // enableImperativeFocus lets a ref of any view focus() and blur().
        var on = prop === 'shouldPressibilityUseW3CPointerEventsForHover' ||
          prop === 'cxxNativeAnimatedEnabled' ||
          prop === 'enableImperativeFocus';
        return function () { return on; };
      },
      has: function () { return true; },
    }),
    // ScrollView imports RN's Keyboard module, which constructs a
    // NativeEventEmitter over this module and throws (fatally, before
    // mount) when it is missing. Desktops have no soft keyboard; the
    // events simply never fire.
    KeyboardObserver: {
      addListener: function () {},
      removeListeners: function () {},
    },
    // Where React and ErrorUtils send uncaught errors.
    ExceptionsManager: {
      reportException: reportException,
      reportFatalException: reportException,
      reportSoftException: reportException,
      updateExceptionMessage: function () {},
      dismissRedbox: function () {},
    },
    // There is no idle signal to wait for, so an idle callback is a
    // zero-delay timer with a generous synthetic deadline.
    NativeIdleCallbacksCxx: {
      requestIdleCallback: function (callback) {
        return setTimer(function () {
          callback({ didTimeout: false, timeRemaining: function () { return 16; } });
        }, 0);
      },
      cancelIdleCallback: function (id) { clearTimer(id); },
    },
    // Reloading and React Native's developer menu are for development
    // bundles; apps call these in release builds too.
    DevSettings: {
      reload: reloadApp,
      reloadWithReason: reloadApp,
      onFastRefresh: function () {},
      setHotLoadingEnabled: function () {},
      setIsDebuggingRemotely: function () {},
      setProfilingEnabled: function () {},
      toggleElementInspector: function () {},
      addMenuItem: function () {},
      openDebugger: function () {},
      setIsShakeToShowDevMenuEnabled: function () {},
      addListener: function () {},
      removeListeners: function () {},
    },
    DevMenu: {
      show: function () {},
      reload: function () {},
      setProfilingEnabled: function () {},
      setHotLoadingEnabled: function () {},
    },
    // PushNotificationIOS, on a device that never granted permission.
    PushNotificationManager: (function () {
      var denied = { alert: false, badge: false, sound: false };
      return {
        getConstants: function () { return {}; },
        checkPermissions: function (callback) { callback(denied); },
        requestPermissions: function () { return Promise.resolve(denied); },
        getInitialNotification: function () { return Promise.resolve(null); },
        addListener: function () {},
        removeListeners: function () {},
      };
    })(),
    // RN's StatusBar (in both blank app templates) reaches this module
    // through getEnforcing. A desktop window has no status bar, so every
    // call is a no-op and the bar is zero high.
    StatusBarManager: {
      getConstants: function () { return { HEIGHT: 0, DEFAULT_BACKGROUND_COLOR: 0 }; },
      getHeight: function (callback) { callback({ height: 0 }); },
      setStyle: function () {},
      setHidden: function () {},
      setNetworkActivityIndicatorVisible: function () {},
      setColor: function () {},
      setTranslucent: function () {},
      addListener: function () {},
      removeListeners: function () {},
    },
  };

  // Host -> JS entry points (called from Rust through the JSI shim).
  globalThis.__rngpu = {
    fireTimer: function (id) {
      var t = timers.get(id);
      if (!t) return;
      if (t.repeat != null) {
        host.scheduleTimer(id, t.repeat);
      } else {
        timers.delete(id);
      }
      t.fn.apply(null, t.args);
    },
    settle: function (id, ok, text) {
      var promise = promises.get(id);
      if (!promise) return;
      promises.delete(id);
      if (ok) promise.resolve(JSON.parse(text));
      else promise.reject(new Error(text));
    },
    emit: function (event, json) {
      globalThis.__rngpuCallModule('RCTDeviceEventEmitter', 'emit', event, JSON.parse(json));
    },
    frame: function () {
      var now = performance.now();
      var batch = rafCallbacks;
      rafCallbacks = new Map();
      rafBatch = batch;
      var ids = [];
      batch.forEach(function (_fn, id) { ids.push(id); });
      // One failing callback must not cost the others their frame.
      var failed = false;
      var error;
      for (var i = 0; i < ids.length; i++) {
        var fn = batch.get(ids[i]);
        if (!fn) continue;
        batch.delete(ids[i]);
        try {
          fn(now);
        } catch (e) {
          if (!failed) error = e;
          failed = true;
        }
      }
      rafBatch = null;
      if (failed) throw error;
    },
  };
})();

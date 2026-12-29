//! Native modules in Rust: what `TurboModuleRegistry.get('Name')` answers
//! with in the app's JavaScript.
//!
//! The host's own modules (`networking`, `system`, ...) and an embedding
//! application's use the same interface. An application registers its
//! modules before it calls [`crate::run`]:
//!
//! ```no_run
//! use rngpu_shell::native_module::{register, Module};
//! use rngpu_shell::native_module::serde_json::json;
//!
//! register("Battery", |host| {
//!     let events = host.clone();
//!     Module::new()
//!         .constant("unit", "percent")
//!         .method("level", |_args| Ok(json!(80)))
//!         .promise("refresh", move |_args, promise| {
//!             let events = events.clone();
//!             std::thread::spawn(move || {
//!                 events.emit("batteryChanged", json!({ "level": 79 }));
//!                 promise.resolve(79);
//!             });
//!         })
//! });
//! ```
//!
//! ```js
//! const Battery = TurboModuleRegistry.getEnforcing('Battery');
//! Battery.getConstants().unit;
//! Battery.level();
//! await Battery.refresh();
//! new NativeEventEmitter(Battery).addListener('batteryChanged', ...);
//! ```
//!
//! Arguments, results and event payloads cross as JSON. Methods run on the
//! main thread, inside the JavaScript call, so anything slow belongs on a
//! thread of its own: [`Host`] and [`Promise`] can be sent to one, and
//! wake the window when they are used.

pub(crate) mod blobs;
pub(crate) mod clipboard;
mod crypto;
mod file_dialog;
mod files;
mod fonts;
#[cfg(feature = "networking")]
pub(crate) mod http;
#[cfg(not(feature = "networking"))]
#[path = "http_off.rs"]
pub(crate) mod http;
mod image_loader;
#[cfg(feature = "intl")]
mod intl;
mod networking;
#[cfg(feature = "secrets")]
mod secrets;
#[cfg(feature = "sqlite")]
mod sqlite;
mod storage;
pub(crate) mod system;
mod touches;
#[cfg(feature = "networking")]
mod websocket;
#[cfg(not(feature = "networking"))]
#[path = "websocket_off.rs"]
mod websocket;

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::Display;
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};

use serde_json::{json, Map, Value};

/// What a method returns: a JSON value, or the message of the error the
/// JavaScript call throws.
pub type CallResult = Result<Value, String>;

type MethodFn = Box<dyn Fn(&[Value]) -> CallResult>;
type PromiseFn = Box<dyn Fn(&[Value], Promise)>;
type CallbackFn = Box<dyn Fn(&[Value]) -> Vec<Value>>;

enum Handler {
    Method(MethodFn),
    Promise(PromiseFn),
    Callback(CallbackFn),
}

/// One native module: its constants and methods.
#[derive(Default)]
pub struct Module {
    constants: Map<String, Value>,
    handlers: HashMap<String, Handler>,
}

impl Module {
    pub fn new() -> Self {
        Self::default()
    }

    /// A value in what the module's `getConstants()` returns.
    pub fn constant(mut self, name: &str, value: impl Into<Value>) -> Self {
        self.constants.insert(name.into(), value.into());
        self
    }

    /// A method that answers at once. An error is thrown in JavaScript.
    pub fn method(mut self, name: &str, f: impl Fn(&[Value]) -> CallResult + 'static) -> Self {
        self.handlers
            .insert(name.into(), Handler::Method(Box::new(f)));
        self
    }

    /// A method that returns a JavaScript promise.
    pub fn promise(mut self, name: &str, f: impl Fn(&[Value], Promise) + 'static) -> Self {
        self.handlers
            .insert(name.into(), Handler::Promise(Box::new(f)));
        self
    }

    /// A method that answers through a callback, as React Native's older
    /// modules do: the first function among the arguments is called with
    /// the values `f` returns, before the method returns.
    pub fn callback(mut self, name: &str, f: impl Fn(&[Value]) -> Vec<Value> + 'static) -> Self {
        self.handlers
            .insert(name.into(), Handler::Callback(Box::new(f)));
        self
    }

    /// What the prelude builds the JavaScript object from.
    fn describe(&self) -> Value {
        let (mut methods, mut promises, mut callbacks) = (vec![], vec![], vec![]);
        for (name, handler) in &self.handlers {
            match handler {
                Handler::Method(_) => methods.push(name),
                Handler::Promise(_) => promises.push(name),
                Handler::Callback(_) => callbacks.push(name),
            }
        }
        for names in [&mut methods, &mut promises, &mut callbacks] {
            names.sort_unstable();
        }
        json!({
            "constants": self.constants,
            "methods": methods,
            "promises": promises,
            "callbacks": callbacks,
        })
    }
}

/// What reaches JavaScript later, from any thread.
pub(crate) enum Message {
    Settle {
        promise: u32,
        result: CallResult,
    },
    Emit {
        event: String,
        payload: Value,
    },
    /// An image finished loading: the frame that lacked it is stale.
    Repaint,
    /// A font file the app asked for.
    Font {
        name: String,
        bytes: Vec<u8>,
        promise: Promise,
    },
}

type Wake = Arc<Mutex<Option<Box<dyn Fn() + Send>>>>;

/// A module's way back to the application, usable from any thread.
#[derive(Clone)]
pub struct Host {
    queue: Sender<Message>,
    wake: Wake,
}

impl Host {
    /// Emit a device event (`NativeEventEmitter`, `DeviceEventEmitter`).
    pub fn emit(&self, event: &str, payload: impl Into<Value>) {
        self.send(Message::Emit {
            event: event.into(),
            payload: payload.into(),
        });
    }

    pub(crate) fn repaint(&self) {
        self.send(Message::Repaint);
    }

    fn send(&self, message: Message) {
        // The receiver is gone once the runtime is: nobody is left to tell.
        if self.queue.send(message).is_err() {
            return;
        }
        if let Some(wake) = &*self.wake.lock().unwrap_or_else(PoisonError::into_inner) {
            wake();
        }
    }
}

/// The promise of one call. Dropping it unanswered rejects it, so a
/// caller never waits for a reply that cannot come.
pub struct Promise {
    id: u32,
    host: Host,
    settled: bool,
}

impl Promise {
    pub fn resolve(self, value: impl Into<Value>) {
        self.settle(Ok(value.into()));
    }

    pub fn reject(self, message: impl Display) {
        self.settle(Err(message.to_string()));
    }

    pub fn settle(mut self, result: CallResult) {
        self.settled = true;
        self.host.send(Message::Settle {
            promise: self.id,
            result,
        });
    }
}

impl Drop for Promise {
    fn drop(&mut self) {
        if !self.settled {
            self.host.send(Message::Settle {
                promise: self.id,
                result: Err("the native module dropped the call without answering".into()),
            });
        }
    }
}

type Create = Arc<dyn Fn(&Host) -> Module + Send + Sync>;

static REGISTERED: Mutex<Vec<(String, Create)>> = Mutex::new(Vec::new());

/// Add a native module, or replace one of the host's. Call before
/// [`crate::run`]; `create` runs when JavaScript first asks for `name`.
pub fn register(name: &str, create: impl Fn(&Host) -> Module + Send + Sync + 'static) {
    REGISTERED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push((name.into(), Arc::new(create)));
}

/// The modules of one JavaScript runtime.
pub(crate) struct Modules {
    host: Host,
    messages: Receiver<Message>,
    /// By name, created on first use; `None` for a name nobody provides.
    live: RefCell<HashMap<String, Option<Rc<Module>>>>,
    pub(crate) system: Rc<system::SystemState>,
    pub(crate) clipboard: Rc<clipboard::Clipboard>,
    pub(crate) fonts: Rc<fonts::Fonts>,
    dialogs: Rc<file_dialog::Dialogs>,
    storage: Rc<storage::Storage>,
    #[cfg(feature = "secrets")]
    secrets: Rc<secrets::Secrets>,
    sockets: Rc<websocket::Sockets>,
    pub(crate) touches: Rc<touches::Touches>,
}

impl Modules {
    pub(crate) fn new() -> Self {
        let (queue, messages) = channel();
        Self {
            host: Host {
                queue,
                wake: Wake::default(),
            },
            messages,
            live: RefCell::default(),
            system: Rc::default(),
            clipboard: Rc::default(),
            fonts: Rc::default(),
            dialogs: Rc::default(),
            storage: Rc::default(),
            #[cfg(feature = "secrets")]
            secrets: Rc::default(),
            sockets: Rc::default(),
            touches: Rc::default(),
        }
    }

    /// Use the user's clipboard, as an app in a window does.
    pub(crate) fn use_system_clipboard(&self) {
        self.clipboard.use_system();
    }

    /// Keep secrets in the operating system's store, as an app in a window does.
    #[cfg(feature = "secrets")]
    pub(crate) fn use_system_secrets(&self) {
        self.secrets.use_system();
    }

    /// The window that the system's file dialogs belong to.
    pub(crate) fn show_dialogs_over(&self, window: std::sync::Arc<winit::window::Window>) {
        self.dialogs.show_over(window);
    }

    /// Keep what the app stores in `dir`. Before the bundle runs.
    pub(crate) fn keep_data_in(&self, dir: std::path::PathBuf) {
        self.storage.keep_in(dir);
    }

    pub(crate) fn host(&self) -> &Host {
        &self.host
    }

    /// How a message from another thread wakes a sleeping event loop.
    pub(crate) fn set_wake(&self, wake: impl Fn() + Send + 'static) {
        *self
            .host
            .wake
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(Box::new(wake));
    }

    pub(crate) fn next_message(&self) -> Option<Message> {
        self.messages.try_recv().ok()
    }

    fn module(&self, name: &str) -> Option<Rc<Module>> {
        if let Some(known) = self.live.borrow().get(name) {
            return known.clone();
        }
        let registered = REGISTERED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .rfind(|(n, _)| n == name)
            .map(|(_, create)| create.clone());
        // An application's module wins over the host's.
        let module = match registered {
            Some(create) => Some(create(&self.host)),
            None => self.built_in(name),
        }
        .map(Rc::new);
        self.live.borrow_mut().insert(name.into(), module.clone());
        module
    }

    fn built_in(&self, name: &str) -> Option<Module> {
        Some(match name {
            "BlobModule" => blobs::module(&self.sockets),
            "Clipboard" | "RNCClipboard" => clipboard::module(&self.clipboard),
            "FileReaderModule" => blobs::file_reader(),
            "ImageLoader" => image_loader::module(),
            "Networking" => networking::module(&self.host),
            "RNCAsyncStorage" => storage::async_storage(&self.storage),
            "RNGPUCrypto" => crypto::module(),
            #[cfg(feature = "dev")]
            "RNGPUDev" => crate::dev::module(),
            "RNGPUFileDialog" => file_dialog::module(&self.dialogs, self.storage.dir()),
            "RNGPUFiles" => files::module(self.storage.dir()),
            "RNGPUFonts" => fonts::module(&self.fonts, &self.host),
            #[cfg(feature = "intl")]
            "RNGPUIntl" => intl::module(),
            "RNGPUKeyValue" => storage::key_value(&self.storage),
            #[cfg(feature = "secrets")]
            "RNGPUSecrets" => secrets::module(&self.secrets),
            #[cfg(feature = "sqlite")]
            "RNGPUSQLite" => sqlite::module(self.storage.dir(), &self.host),
            "RNGPUTouches" => touches::module(&self.touches),
            "SettingsManager" => storage::settings(&self.storage),
            "WebSocketModule" => websocket::module(&self.sockets, &self.host),
            _ => return system::module(name, &self.system, &self.host),
        })
    }

    /// The JSON description of a module, or `None` when there is none.
    pub(crate) fn describe(&self, name: &str) -> Option<String> {
        self.module(name).map(|m| m.describe().to_string())
    }

    /// Call a method. `Ok(None)` is `undefined`: a promise method, or one
    /// that returned null.
    pub(crate) fn call(
        &self,
        module: &str,
        method: &str,
        args_json: &str,
        promise: u32,
    ) -> Result<Option<String>, String> {
        let found = self
            .module(module)
            .ok_or_else(|| format!("no native module named {module}"))?;
        let args: Vec<Value> =
            serde_json::from_str(args_json).map_err(|e| format!("{module}.{method}: {e}"))?;
        match found.handlers.get(method) {
            Some(Handler::Method(f)) => match f(&args)? {
                Value::Null => Ok(None),
                value => Ok(Some(value.to_string())),
            },
            Some(Handler::Promise(f)) => {
                f(
                    &args,
                    Promise {
                        id: promise,
                        host: self.host.clone(),
                        settled: false,
                    },
                );
                Ok(None)
            }
            Some(Handler::Callback(f)) => Ok(Some(Value::Array(f(&args)).to_string())),
            None => Err(format!("{module} has no method {method}")),
        }
    }
}

/// The string argument at `index`, or an error naming it.
pub(crate) fn string_arg(args: &[Value], index: usize) -> Result<&str, String> {
    args.get(index)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("argument {index} must be a string"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn modules_with(
        name: &str,
        create: impl Fn(&Host) -> Module + Send + Sync + 'static,
    ) -> Modules {
        register(name, create);
        Modules::new()
    }

    #[test]
    fn a_registered_module_answers_calls_and_errors() {
        let modules = modules_with("TestCalls", |_| {
            Module::new()
                .constant("unit", "percent")
                .method("add", |args| {
                    Ok(json!(args[0].as_i64().unwrap() + args[1].as_i64().unwrap()))
                })
                .method("nothing", |_| Ok(Value::Null))
                .method("fail", |_| Err("no battery".into()))
        });
        let description: Value =
            serde_json::from_str(&modules.describe("TestCalls").unwrap()).unwrap();
        assert_eq!(description["constants"]["unit"], "percent");
        assert_eq!(description["methods"], json!(["add", "fail", "nothing"]));
        let call = |method, args| modules.call("TestCalls", method, args, 0);
        assert_eq!(call("add", "[2,3]"), Ok(Some("5".into())));
        assert_eq!(call("nothing", "[]"), Ok(None));
        assert_eq!(call("fail", "[]"), Err("no battery".into()));
        assert!(call("missing", "[]").unwrap_err().contains("missing"));
        assert_eq!(modules.describe("TestNobody"), None);
    }

    #[test]
    fn promises_and_events_arrive_from_a_thread_and_wake_the_loop() {
        let modules = modules_with("TestAsync", |host| {
            let host = host.clone();
            Module::new().promise("run", move |_, promise| {
                let host = host.clone();
                std::thread::spawn(move || {
                    host.emit("progress", 50);
                    promise.resolve("done");
                });
            })
        });
        let (woken, wakes) = channel();
        modules.set_wake(move || woken.send(()).unwrap());
        assert_eq!(modules.call("TestAsync", "run", "[]", 7), Ok(None));
        wakes.recv().unwrap();
        wakes.recv().unwrap();
        assert!(matches!(
            modules.next_message(),
            Some(Message::Emit { event, payload }) if event == "progress" && payload == 50
        ));
        assert!(matches!(
            modules.next_message(),
            Some(Message::Settle { promise: 7, result: Ok(value) }) if value == "done"
        ));
        assert!(modules.next_message().is_none());
    }

    #[test]
    fn a_dropped_promise_is_rejected() {
        let modules = modules_with("TestDropped", |_| Module::new().promise("run", |_, _| {}));
        modules.call("TestDropped", "run", "[]", 3).unwrap();
        assert!(matches!(
            modules.next_message(),
            Some(Message::Settle {
                promise: 3,
                result: Err(_)
            })
        ));
    }

    #[test]
    fn an_application_module_replaces_the_hosts() {
        assert!(Modules::new().describe("SourceCode").is_some());
        let modules = modules_with("I18nManager", |_| Module::new().constant("isRTL", true));
        assert!(modules
            .describe("I18nManager")
            .unwrap()
            .contains("\"isRTL\":true"));
    }
}

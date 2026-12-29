//! `RNGPUSecrets`: values an app keeps in the operating system's credential
//! store, for `expo-secure-store` and `react-native-keychain` (their
//! libraries in `libraries/expo/secureStore.js` and `libraries/keychain.js`).
//! The macOS Keychain, Windows Credential Manager and the Secret Service on
//! Linux hold them, under a service named for the app's id. The methods
//! answer at once; a store that is locked or missing throws in JavaScript.
//!
//! A headless run keeps its values in a store of its own, as the clipboard
//! does, so it never touches the user's own.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use keyring_core::{CredentialStore, Entry, Error};
use serde_json::{json, Value};

use super::{string_arg, Module};

type Answer = Result<Value, String>;

/// Where the values are kept.
pub(crate) struct Secrets(RefCell<Backend>);

/// Opens a credential store.
type Opener = fn() -> keyring_core::Result<Arc<CredentialStore>>;

struct Backend {
    /// Opens the store the first time a value is asked for.
    open: Opener,
    /// The store once it is open. An open that failed is tried again.
    store: Option<Arc<CredentialStore>>,
}

/// This run's own store: a fresh in-memory one, kept for the run.
fn memory() -> keyring_core::Result<Arc<CredentialStore>> {
    let store: Arc<CredentialStore> = keyring_core::mock::Store::new()?;
    Ok(store)
}

impl Default for Secrets {
    fn default() -> Self {
        Self(RefCell::new(Backend {
            open: memory,
            store: None,
        }))
    }
}

impl Secrets {
    /// Use the operating system's store, as an app in a window does.
    pub(super) fn use_system(&self) {
        *self.0.borrow_mut() = Backend {
            open: crate::platform::credential_store,
            store: None,
        };
    }

    fn entry(&self, service: &str, key: &str) -> keyring_core::Result<Entry> {
        let mut cell = self.0.borrow_mut();
        let backend = &mut *cell;
        let store = match &backend.store {
            Some(store) => store.clone(),
            None => {
                let store = (backend.open)()?;
                backend.store = Some(store.clone());
                store
            }
        };
        Entry::new_in_store(&store, service, key)
    }

    /// The value under `service` and `key`, or none when there is none.
    fn get(&self, service: &str, key: &str) -> Result<Option<String>, String> {
        match self
            .entry(service, key)
            .and_then(|entry| entry.get_password())
        {
            Ok(value) => Ok(Some(value)),
            Err(Error::NoEntry) => Ok(None),
            Err(error) => Err(describe(error)),
        }
    }

    fn set(&self, service: &str, key: &str, value: &str) -> Result<(), String> {
        self.entry(service, key)
            .and_then(|entry| entry.set_password(value))
            .map_err(describe)
    }

    /// Removing what is not there is fine.
    fn remove(&self, service: &str, key: &str) -> Result<(), String> {
        match self
            .entry(service, key)
            .and_then(|entry| entry.delete_credential())
        {
            Ok(()) | Err(Error::NoEntry) => Ok(()),
            Err(error) => Err(describe(error)),
        }
    }
}

/// What JavaScript is told when the store refuses. A value over the
/// system's limit is refused, not split.
fn describe(error: Error) -> String {
    match error {
        Error::TooLong(what, limit) => format!(
            "the value is too long for this system's credential store: {what} may be {limit} bytes at most"
        ),
        Error::NoStorageAccess(cause) => {
            format!("the credential store cannot be used, perhaps because it is locked: {cause}")
        }
        Error::NoDefaultStore => "this system has no credential store".into(),
        other => other.to_string(),
    }
}

/// The store's service for a name the library gives: the app's id, then the
/// name, so two apps never share a value.
fn service_of(app: &str, service: &str) -> String {
    format!("{app}/{service}")
}

pub(super) fn module(secrets: &Rc<Secrets>) -> Module {
    type Method = fn(&Secrets, &str, &[Value]) -> Answer;
    let app: Rc<str> = crate::assets::app_id().into();
    let method = |f: Method| {
        let (secrets, app) = (secrets.clone(), app.clone());
        move |args: &[Value]| f(&secrets, &app, args)
    };
    Module::new()
        .method(
            "get",
            method(|secrets, app, args| {
                let service = service_of(app, string_arg(args, 0)?);
                Ok(json!(secrets.get(&service, string_arg(args, 1)?)?))
            }),
        )
        .method(
            "set",
            method(|secrets, app, args| {
                let service = service_of(app, string_arg(args, 0)?);
                secrets.set(&service, string_arg(args, 1)?, string_arg(args, 2)?)?;
                Ok(Value::Null)
            }),
        )
        .method(
            "remove",
            method(|secrets, app, args| {
                let service = service_of(app, string_arg(args, 0)?);
                secrets.remove(&service, string_arg(args, 1)?)?;
                Ok(Value::Null)
            }),
        )
}

#[cfg(test)]
mod tests {
    use std::any::Any;
    use std::collections::HashMap;

    use keyring_core::api::CredentialStoreApi;

    use super::super::Modules;
    use super::*;

    /// A store that is locked: it refuses every entry.
    struct Locked;

    impl CredentialStoreApi for Locked {
        fn vendor(&self) -> String {
            "test".into()
        }

        fn id(&self) -> String {
            "locked".into()
        }

        fn build(
            &self,
            _service: &str,
            _user: &str,
            _modifiers: Option<&HashMap<&str, &str>>,
        ) -> keyring_core::Result<Entry> {
            Err(Error::NoStorageAccess("the test store is locked".into()))
        }

        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    fn call(modules: &Modules, method: &str, args: Value) -> Result<Value, String> {
        modules
            .call("RNGPUSecrets", method, &args.to_string(), 0)
            .map(|answer| answer.map_or(Value::Null, |text| serde_json::from_str(&text).unwrap()))
    }

    #[test]
    fn a_value_is_kept_per_service_and_key_until_it_is_removed() {
        let modules = Modules::new();
        let ok = |method, args| call(&modules, method, args).unwrap();
        assert_eq!(ok("get", json!(["svc", "k"])), Value::Null);
        ok("set", json!(["svc", "k", "first"]));
        ok("set", json!(["other", "k", "second"]));
        assert_eq!(ok("get", json!(["svc", "k"])), "first");
        assert_eq!(ok("get", json!(["other", "k"])), "second");
        ok("set", json!(["svc", "k", "again"]));
        assert_eq!(ok("get", json!(["svc", "k"])), "again");
        ok("remove", json!(["svc", "k"]));
        ok("remove", json!(["svc", "k"]));
        assert_eq!(ok("get", json!(["svc", "k"])), Value::Null);
        assert_eq!(ok("get", json!(["other", "k"])), "second");
    }

    #[test]
    fn a_missing_argument_is_an_error_for_javascript() {
        let modules = Modules::new();
        assert!(call(&modules, "set", json!(["svc", "k", 3])).is_err());
        assert!(call(&modules, "get", json!([])).is_err());
    }

    #[test]
    fn a_locked_store_is_an_error_not_a_panic() {
        fn locked() -> keyring_core::Result<Arc<CredentialStore>> {
            let store: Arc<CredentialStore> = Arc::new(Locked);
            Ok(store)
        }
        let secrets = Secrets(RefCell::new(Backend {
            open: locked,
            store: None,
        }));
        let error = secrets.get("svc", "k").unwrap_err();
        assert!(error.contains("locked"), "{error}");
        assert!(secrets.set("svc", "k", "v").unwrap_err().contains("locked"));
        assert!(secrets.remove("svc", "k").is_err());
    }

    #[test]
    fn a_value_over_the_systems_limit_says_what_the_limit_is() {
        let message = describe(Error::TooLong("password encoded as UTF-16".into(), 2560));
        assert!(message.contains("2560 bytes"), "{message}");
    }

    #[test]
    fn a_service_is_named_for_the_app() {
        assert_eq!(
            service_of("com.example.app", "expo"),
            "com.example.app/expo"
        );
    }
}

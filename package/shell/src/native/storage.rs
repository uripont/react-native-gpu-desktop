//! What an app keeps between runs: `RNCAsyncStorage`, which
//! @react-native-async-storage/async-storage asks for, React Native's
//! `SettingsManager`, and `RNGPUKeyValue`, whose methods answer at once,
//! for libraries with a synchronous store.
//!
//! A store is a folder with one file per key, all read on first use. A file
//! holds `[key, value]` as JSON and replaces the previous one in one step,
//! so a crash leaves the old value or the new one.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use serde_json::{json, Map, Value};

use super::{string_arg, Module};

const ASYNC_STORAGE: &str = "async-storage";
const SETTINGS: &str = "settings";
const KEY_VALUE: &str = "key-value";

/// The app's stores by name. Without a folder they last as long as the run.
#[derive(Default)]
pub(crate) struct Storage {
    dir: RefCell<Option<PathBuf>>,
    stores: RefCell<BTreeMap<&'static str, Store>>,
}

impl Storage {
    /// Keep the stores in `dir`. Before the first use of any.
    pub(super) fn keep_in(&self, dir: PathBuf) {
        *self.dir.borrow_mut() = Some(dir);
    }

    /// The folder the stores are kept in, when the app has one.
    pub(super) fn dir(&self) -> Option<PathBuf> {
        self.dir.borrow().clone()
    }

    fn with<T>(&self, name: &'static str, f: impl FnOnce(&mut Store) -> T) -> T {
        let mut stores = self.stores.borrow_mut();
        let store = stores
            .entry(name)
            .or_insert_with(|| Store::open(self.dir.borrow().as_ref().map(|dir| dir.join(name))));
        f(store)
    }
}

struct Store {
    dir: Option<PathBuf>,
    entries: BTreeMap<String, String>,
}

impl Store {
    fn open(dir: Option<PathBuf>) -> Self {
        let mut entries = BTreeMap::new();
        let files = dir.as_ref().and_then(|dir| std::fs::read_dir(dir).ok());
        for file in files.into_iter().flatten().flatten() {
            let path = file.path();
            // A write that was cut short leaves its temporary file.
            if path.extension().is_none_or(|ext| ext != "json") {
                continue;
            }
            let entry = std::fs::read(&path)
                .map_err(|e| e.to_string())
                .and_then(|bytes| serde_json::from_slice(&bytes).map_err(|e| e.to_string()));
            match entry {
                Ok((key, value)) => {
                    entries.insert(key, value);
                }
                Err(e) => log::warn!("cannot read {}: {e}", path.display()),
            }
        }
        Self { dir, entries }
    }

    fn get(&self, key: &str) -> Option<&String> {
        self.entries.get(key)
    }

    fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        if self.get(key).is_some_and(|old| old == value) {
            return Ok(());
        }
        if let Some(dir) = &self.dir {
            write(dir, key, value).map_err(|e| format!("cannot store {key:?}: {e}"))?;
        }
        self.entries.insert(key.into(), value.into());
        Ok(())
    }

    fn remove(&mut self, key: &str) -> Result<(), String> {
        if self.entries.remove(key).is_none() {
            return Ok(());
        }
        match &self.dir {
            Some(dir) => std::fs::remove_file(dir.join(file_name(key)))
                .map_err(|e| format!("cannot remove {key:?}: {e}")),
            None => Ok(()),
        }
    }

    fn keys(&self) -> Vec<String> {
        self.entries.keys().cloned().collect()
    }
}

fn write(dir: &Path, key: &str, value: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let file = dir.join(file_name(key));
    let temporary = file.with_extension("new");
    std::fs::write(&temporary, json!([key, value]).to_string())?;
    std::fs::rename(temporary, file)
}

/// Any key makes a valid name of this length on every file system, also on
/// those that ignore case. It is the 128-bit FNV-1a hash: a name has to be
/// the same in every version of the host.
fn file_name(key: &str) -> String {
    const OFFSET: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
    const PRIME: u128 = 0x0000_0000_0100_0000_0000_0000_0000_013b;
    let hash = key.bytes().fold(OFFSET, |hash, byte| {
        (hash ^ u128::from(byte)).wrapping_mul(PRIME)
    });
    format!("{hash:032x}.json")
}

pub(super) fn async_storage(storage: &Rc<Storage>) -> Module {
    // Every method ends in a callback: `(errors)` or `(errors, result)`.
    type Answer = Result<Value, String>;
    let method = |f: fn(&mut Store, &[Value]) -> Answer| {
        let storage = storage.clone();
        move |args: &[Value]| match storage.with(ASYNC_STORAGE, |store| f(store, args)) {
            Ok(result) => vec![Value::Null, result],
            Err(message) => vec![json!([{ "message": message }])],
        }
    };
    Module::new()
        .callback(
            "multiGet",
            method(|store, args| {
                let keys = strings(args)?.into_iter();
                Ok(keys.map(|key| json!([key, store.get(key)])).collect())
            }),
        )
        .callback(
            "multiSet",
            method(|store, args| {
                for (key, value) in pairs(args)? {
                    store.set(key, value)?;
                }
                Ok(Value::Null)
            }),
        )
        .callback(
            "multiMerge",
            method(|store, args| {
                for (key, value) in pairs(args)? {
                    let merged = match store.get(key) {
                        Some(old) => merge(old, value)?,
                        None => value.into(),
                    };
                    store.set(key, &merged)?;
                }
                Ok(Value::Null)
            }),
        )
        .callback(
            "multiRemove",
            method(|store, args| {
                for key in strings(args)? {
                    store.remove(key)?;
                }
                Ok(Value::Null)
            }),
        )
        .callback("getAllKeys", method(|store, _| Ok(json!(store.keys()))))
        .callback(
            "clear",
            method(|store, _| {
                for key in store.keys() {
                    store.remove(&key)?;
                }
                Ok(Value::Null)
            }),
        )
}

/// The settings are read once, as a constant; `Settings.js` keeps its copy
/// current.
pub(super) fn settings(storage: &Rc<Storage>) -> Module {
    let settings: Map<String, Value> = storage.with(SETTINGS, |store| {
        let parse = |(key, value): (&String, &String)| {
            Some((key.clone(), serde_json::from_str(value).ok()?))
        };
        store.entries.iter().filter_map(parse).collect()
    });
    let (setting, deleting) = (storage.clone(), storage.clone());
    Module::new()
        .constant("settings", settings)
        .method("setValues", move |args| {
            let values = args.first().and_then(Value::as_object);
            let values = values.ok_or("argument 0 must be an object")?;
            setting.with(SETTINGS, |store| {
                values.iter().try_for_each(|(key, value)| match value {
                    Value::Null => store.remove(key),
                    value => store.set(key, &value.to_string()),
                })
            })?;
            Ok(Value::Null)
        })
        .method("deleteValues", move |args| {
            deleting.with(SETTINGS, |store| {
                strings(args)?
                    .into_iter()
                    .try_for_each(|key| store.remove(key))
            })?;
            Ok(Value::Null)
        })
}

pub(super) fn key_value(storage: &Rc<Storage>) -> Module {
    let method = |f: fn(&mut Store, &[Value]) -> Result<Value, String>| {
        let storage = storage.clone();
        move |args: &[Value]| storage.with(KEY_VALUE, |store| f(store, args))
    };
    Module::new()
        .method(
            "getItem",
            method(|store, args| Ok(json!(store.get(string_arg(args, 0)?)))),
        )
        .method(
            "setItem",
            method(|store, args| {
                store.set(string_arg(args, 0)?, string_arg(args, 1)?)?;
                Ok(Value::Null)
            }),
        )
        .method(
            "removeItem",
            method(|store, args| {
                store.remove(string_arg(args, 0)?)?;
                Ok(Value::Null)
            }),
        )
        .method("keys", method(|store, _| Ok(json!(store.keys()))))
}

fn strings(args: &[Value]) -> Result<Vec<&str>, String> {
    let list = args.first().and_then(Value::as_array);
    list.and_then(|list| list.iter().map(Value::as_str).collect())
        .ok_or_else(|| "argument 0 must be an array of strings".into())
}

fn pairs(args: &[Value]) -> Result<Vec<(&str, &str)>, String> {
    let list = args.first().and_then(Value::as_array);
    list.and_then(|list| {
        list.iter()
            .map(|pair| Some((pair.get(0)?.as_str()?, pair.get(1)?.as_str()?)))
            .collect()
    })
    .ok_or_else(|| "argument 0 must be an array of [key, value], both strings".into())
}

/// `new` over `old`, object by object, as `mergeItem` documents.
fn merge(old: &str, new: &str) -> Result<String, String> {
    fn over(old: &mut Value, new: Value) {
        match (old, new) {
            (Value::Object(old), Value::Object(new)) => {
                for (key, value) in new {
                    over(old.entry(key).or_insert(Value::Null), value);
                }
            }
            (old, new) => *old = new,
        }
    }
    let parse = |text| serde_json::from_str::<Value>(text).map_err(|e| format!("not JSON: {e}"));
    let mut merged = parse(old)?;
    over(&mut merged, parse(new)?);
    Ok(merged.to_string())
}

#[cfg(test)]
mod tests {
    use super::super::Modules;
    use super::*;

    fn call(modules: &Modules, module: &str, method: &str, args: Value) -> Value {
        let answer = modules.call(module, method, &args.to_string(), 0).unwrap();
        answer.map_or(Value::Null, |text| serde_json::from_str(&text).unwrap())
    }

    /// Runs `f` as one run of an app whose data is in `dir`.
    fn run(dir: &Path, f: impl Fn(&dyn Fn(&str, &str, Value) -> Value)) {
        let modules = Modules::new();
        modules.storage.keep_in(dir.into());
        f(&|module, method, args| call(&modules, module, method, args));
    }

    #[test]
    fn what_one_run_stores_the_next_one_reads() {
        let dir = std::env::temp_dir().join(format!("rngpu-storage-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        run(&dir, |call| {
            let set = json!([[["a/b", "1"], ["A/B", "{\"x\":{\"y\":1}}"], ["gone", ""]]]);
            assert_eq!(
                call("RNCAsyncStorage", "multiSet", set),
                json!([null, null])
            );
            let merge = json!([[["A/B", "{\"x\":{\"z\":2}}"]]]);
            call("RNCAsyncStorage", "multiMerge", merge);
            call("RNCAsyncStorage", "multiRemove", json!([["gone", "never"]]));
            call(
                "SettingsManager",
                "setValues",
                json!([{ "volume": 3, "old": null }]),
            );
            call("RNGPUKeyValue", "setItem", json!(["k", "v"]));
        });
        run(&dir, |call| {
            let get = json!([["a/b", "A/B", "gone"]]);
            assert_eq!(
                call("RNCAsyncStorage", "multiGet", get),
                json!([
                    null,
                    [
                        ["a/b", "1"],
                        ["A/B", "{\"x\":{\"y\":1,\"z\":2}}"],
                        ["gone", null]
                    ]
                ])
            );
            assert_eq!(
                call("RNCAsyncStorage", "getAllKeys", json!([])),
                json!([null, ["A/B", "a/b"]])
            );
            assert_eq!(call("RNGPUKeyValue", "getItem", json!(["k"])), "v");
            call("RNCAsyncStorage", "clear", json!([]));
        });
        let modules = Modules::new();
        modules.storage.keep_in(dir.clone());
        assert_eq!(
            call(&modules, "RNCAsyncStorage", "getAllKeys", json!([])),
            json!([null, []])
        );
        let settings = modules.describe("SettingsManager").unwrap();
        assert!(
            settings.contains(r#""settings":{"volume":3}"#),
            "{settings}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn without_a_folder_a_run_keeps_its_data_to_itself() {
        let (one, other) = (Modules::new(), Modules::new());
        call(&one, "RNGPUKeyValue", "setItem", json!(["k", "v"]));
        assert_eq!(call(&one, "RNGPUKeyValue", "keys", json!([])), json!(["k"]));
        assert_eq!(call(&other, "RNGPUKeyValue", "keys", json!([])), json!([]));
    }

    #[test]
    fn a_wrong_argument_reaches_the_callback_as_an_error() {
        let answer = call(
            &Modules::new(),
            "RNCAsyncStorage",
            "multiSet",
            json!([[["k", 1]]]),
        );
        assert!(answer[0][0]["message"]
            .as_str()
            .unwrap()
            .contains("strings"));
    }

    #[test]
    fn a_key_keeps_its_file_name() {
        // FNV-1a's published value for the empty string.
        assert_eq!(file_name(""), "6c62272e07bb014262b821756295c58d.json");
    }
}

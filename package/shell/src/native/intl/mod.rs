//! `RNGPUIntl`: numbers, dates, plurals, lists and sorting for the `Intl`
//! that package/js/intl.js gives JavaScript, from ICU4X. The rules of the
//! specification about options live in the JavaScript; each call here takes
//! a complete configuration and what to format, and answers with parts, as
//! `formatToParts` does.

mod date_time;
mod number;
mod text;

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::{self, Display};
use std::rc::Rc;

use icu_locale_core::Locale;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use writeable::{Part, PartsWrite, Writeable};

use super::{string_arg, Module};
use crate::hermes::unicode::system_locale;

pub(super) fn module() -> Module {
    let numbers = Cache::new(number::NumberFormat::new);
    let plurals = Cache::new(number::Plurals::new);
    let plural_names = plurals.clone();
    let dates = Cache::new(date_time::DateTimeFormat::new);
    let relative = Cache::new(date_time::RelativeTime::new);
    let lists = Cache::new(text::List::new);
    let collators = Cache::new(text::Collation::new);
    Module::new()
        .constant("locale", system_locale().to_string())
        // The locale to use for one the app asks for, or null for one that
        // is not known.
        .method("lookUp", |args| {
            let tag = string_arg(args, 0)?;
            let locale = parse_locale(tag)?;
            Ok(json!({
                "tag": locale.to_string(),
                "known": date_time::is_known(&locale),
            }))
        })
        .method("timeZone", |args| {
            Ok(date_time::time_zone_name(string_arg(args, 0)?).into())
        })
        .method("number", move |args| {
            let format = numbers.get(args)?;
            Ok(format.format(string_arg(args, 1)?)?.into_json())
        })
        .method("plural", move |args| {
            Ok(plurals.get(args)?.category(string_arg(args, 1)?)?.into())
        })
        .method("pluralCategories", move |args| {
            Ok(plural_names.get(args)?.categories().into())
        })
        .method("dateTime", move |args| {
            let ms = args
                .get(1)
                .and_then(Value::as_f64)
                .ok_or("a date is a number of milliseconds")?;
            Ok(dates.get(args)?.format(ms)?.into_json())
        })
        .method("relativeTime", move |args| {
            let format = relative.get(args)?;
            Ok(format.format(string_arg(args, 1)?)?.into_json())
        })
        .method("list", move |args| {
            let items = args.get(1).and_then(Value::as_array);
            let items = items
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>();
            Ok(lists.get(args)?.format(&items).into_json())
        })
        .method("compare", move |args| {
            let (left, right) = (string_arg(args, 1)?, string_arg(args, 2)?);
            Ok(collators.get(args)?.compare(left, right).into())
        })
}

fn parse_locale(tag: &str) -> Result<Locale, String> {
    Locale::try_from_str(tag).map_err(|_| format!("Incorrect locale information provided: {tag}"))
}

/// ICU4X's errors, for JavaScript. They are not expected: the data of every
/// locale is built in.
fn text(error: impl Display) -> String {
    error.to_string()
}

/// Formatters by their configuration: building one takes far longer than
/// using it, and apps use a few, often made anew for every call.
struct Cache<T> {
    #[allow(clippy::type_complexity)]
    create: Rc<dyn Fn(&Value) -> Result<T, String>>,
    ready: Rc<RefCell<HashMap<String, Rc<T>>>>,
}

impl<T> Clone for Cache<T> {
    fn clone(&self) -> Self {
        Self {
            create: self.create.clone(),
            ready: self.ready.clone(),
        }
    }
}

impl<T> Cache<T> {
    const MAX: usize = 64;

    fn new<C: DeserializeOwned>(create: impl Fn(C) -> Result<T, String> + 'static) -> Self {
        Self {
            create: Rc::new(move |config| {
                create(serde_json::from_value(config.clone()).map_err(text)?)
            }),
            ready: Rc::default(),
        }
    }

    /// The formatter of the configuration in a call's first argument.
    fn get(&self, args: &[Value]) -> Result<Rc<T>, String> {
        let config = args.first().unwrap_or(&Value::Null);
        let key = config.to_string();
        if let Some(ready) = self.ready.borrow().get(&key) {
            return Ok(ready.clone());
        }
        let made = Rc::new((self.create)(config)?);
        let mut ready = self.ready.borrow_mut();
        if ready.len() >= Self::MAX {
            ready.clear();
        }
        ready.insert(key, made.clone());
        Ok(made)
    }
}

/// A formatted text as `formatToParts` gives it: a type and a text each.
#[derive(Debug, Default, PartialEq)]
struct Parts(Vec<(&'static str, String)>);

impl Parts {
    /// What a formatter writes, with the parts of one of its libraries: a
    /// date's year is also a number's integer, for example.
    fn of(formatted: &impl Writeable, category: &'static str) -> Result<Self, String> {
        let mut writer = Writer {
            parts: Self::default(),
            category,
            current: "literal",
        };
        formatted.write_to_parts(&mut writer).map_err(text)?;
        Ok(writer.parts)
    }

    fn push(&mut self, kind: &'static str, text: &str) {
        if text.is_empty() {
            return;
        }
        match self.0.last_mut() {
            Some((last, so_far)) if *last == kind => so_far.push_str(text),
            _ => self.0.push((kind, text.into())),
        }
    }

    fn into_json(self) -> Value {
        self.0
            .into_iter()
            .map(|(kind, value)| json!({ "type": kind, "value": value }))
            .collect()
    }

    #[cfg(test)]
    fn text(&self) -> String {
        self.0.iter().map(|(_, text)| text.as_str()).collect()
    }
}

struct Writer {
    parts: Parts,
    category: &'static str,
    current: &'static str,
}

impl fmt::Write for Writer {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.parts.push(self.current, text);
        Ok(())
    }
}

impl PartsWrite for Writer {
    type SubPartsWrite = Self;

    fn with_part(
        &mut self,
        part: Part,
        mut write: impl FnMut(&mut Self) -> fmt::Result,
    ) -> fmt::Result {
        let outer = self.current;
        if part.category == self.category {
            self.current = part.value;
        }
        let result = write(self);
        self.current = outer;
        result
    }
}

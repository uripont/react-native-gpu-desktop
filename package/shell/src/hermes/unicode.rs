//! Unicode text for JavaScript's `String` and `Date`, with ICU4X: what
//! `unicode.cpp` gives Hermes in place of each OS's own library.

use std::ffi::c_void;

use icu_casemap::CaseMapper;
use icu_locale_core::{locale, LanguageIdentifier, Locale};
use icu_normalizer::{ComposingNormalizerBorrowed, DecomposingNormalizerBorrowed};

type Text = extern "C" fn(*mut c_void, *const u16, usize);

/// The user's language and region, as the system reports it.
pub(crate) fn system_locale() -> Locale {
    sys_locale::get_locale()
        .and_then(|tag| Locale::try_from_str(&tag).ok())
        .unwrap_or(locale!("en-US"))
}

/// # Safety
/// `text` must be valid for `len` code units, unless `len` is 0.
unsafe fn units<'a>(text: *const u16, len: usize) -> &'a [u16] {
    if len == 0 {
        &[]
    } else {
        std::slice::from_raw_parts(text, len)
    }
}

fn answer(reply: Text, buffer: *mut c_void, text: &[u16]) {
    reply(buffer, text.as_ptr(), text.len());
}

/// The user's language's order.
#[cfg(feature = "collation")]
fn compare(left: &[u16], right: &[u16]) -> std::cmp::Ordering {
    use icu_collator::{options::CollatorOptions, Collator, CollatorBorrowed};
    use std::cell::OnceCell;
    // JavaScript runs on one thread, and sorting calls this a lot.
    thread_local! {
        static COLLATOR: OnceCell<Option<CollatorBorrowed<'static>>> = const { OnceCell::new() };
    }
    COLLATOR.with(|collator| {
        let collator = collator.get_or_init(|| {
            Collator::try_new((&system_locale()).into(), CollatorOptions::default()).ok()
        });
        match collator {
            Some(collator) => collator.compare_utf16(left, right),
            None => left.cmp(right),
        }
    })
}

/// Without the languages' orders, the one `<` has.
#[cfg(not(feature = "collation"))]
fn compare(left: &[u16], right: &[u16]) -> std::cmp::Ordering {
    left.cmp(right)
}

#[no_mangle]
extern "C" fn rngpu_unicode_compare(
    left: *const u16,
    left_len: usize,
    right: *const u16,
    right_len: usize,
) -> i32 {
    // SAFETY: Hermes passes two strings that live through the call.
    let (left, right) = unsafe { (units(left, left_len), units(right, right_len)) };
    compare(left, right) as i32
}

/// `text` in the other case. Half of a surrogate pair stays as it is.
fn convert_case(text: &[u16], upper: bool, language: &LanguageIdentifier) -> Vec<u16> {
    let mapper = CaseMapper::new();
    let mut out = Vec::with_capacity(text.len());
    let mut run = String::new();
    let flush = |run: &mut String, out: &mut Vec<u16>| {
        let converted = if upper {
            mapper.uppercase_to_string(run, language)
        } else {
            mapper.lowercase_to_string(run, language)
        };
        out.extend(converted.encode_utf16());
        run.clear();
    };
    for unit in char::decode_utf16(text.iter().copied()) {
        match unit {
            Ok(c) => run.push(c),
            Err(lone) => {
                flush(&mut run, &mut out);
                out.push(lone.unpaired_surrogate());
            }
        }
    }
    flush(&mut run, &mut out);
    out
}

#[no_mangle]
extern "C" fn rngpu_unicode_case(
    text: *const u16,
    len: usize,
    upper: bool,
    use_locale: bool,
    reply: Text,
    buffer: *mut c_void,
) {
    // SAFETY: as in `rngpu_unicode_compare`.
    let text = unsafe { units(text, len) };
    let language = if use_locale {
        system_locale().id
    } else {
        LanguageIdentifier::UNKNOWN
    };
    answer(reply, buffer, &convert_case(text, upper, &language));
}

#[no_mangle]
extern "C" fn rngpu_unicode_normalize(
    text: *const u16,
    len: usize,
    form: u32,
    reply: Text,
    buffer: *mut c_void,
) {
    // SAFETY: as in `rngpu_unicode_compare`.
    let text = unsafe { units(text, len) };
    // Hermes's NormalizationForm: C, D, KC, KD.
    let normalized = match form {
        0 => ComposingNormalizerBorrowed::new_nfc().normalize_utf16(text),
        1 => DecomposingNormalizerBorrowed::new_nfd().normalize_utf16(text),
        2 => ComposingNormalizerBorrowed::new_nfkc().normalize_utf16(text),
        _ => DecomposingNormalizerBorrowed::new_nfkd().normalize_utf16(text),
    };
    answer(reply, buffer, &normalized);
}

/// `Date`'s toLocaleString and its relatives, for a build without `Intl`;
/// with it, package/js/intl.js replaces them.
#[no_mangle]
extern "C" fn rngpu_unicode_date(
    unix_ms: f64,
    date: bool,
    time: bool,
    reply: Text,
    buffer: *mut c_void,
) {
    let text = plain_date(unix_ms, date, time);
    answer(reply, buffer, &text.encode_utf16().collect::<Vec<_>>());
}

/// ISO 8601 in UTC, which no locale misreads.
fn plain_date(unix_ms: f64, date: bool, time: bool) -> String {
    let seconds = (unix_ms / 1000.0).floor() as i64;
    let (days, second) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let mut parts = Vec::new();
    if date {
        parts.push(format!("{year:04}-{month:02}-{day:02}"));
    }
    if time {
        let (h, m, s) = (second / 3600, second / 60 % 60, second % 60);
        parts.push(format!("{h:02}:{m:02}:{s:02}Z"));
    }
    parts.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn case(text: &str, upper: bool, language: LanguageIdentifier) -> String {
        let units: Vec<u16> = text.encode_utf16().collect();
        String::from_utf16(&convert_case(&units, upper, &language)).unwrap()
    }

    #[test]
    fn case_follows_the_language_and_keeps_lone_surrogates() {
        assert_eq!(case("Straße", true, LanguageIdentifier::UNKNOWN), "STRASSE");
        assert_eq!(case("ΟΔΟΣ", false, LanguageIdentifier::UNKNOWN), "οδος");
        assert_eq!(case("i", true, locale!("tr").id), "İ");
        let lone = [0x61, 0xd800, 0x62];
        assert_eq!(
            convert_case(&lone, true, &LanguageIdentifier::UNKNOWN),
            [0x41, 0xd800, 0x42]
        );
    }

    #[test]
    fn plain_dates() {
        assert_eq!(plain_date(0.0, true, true), "1970-01-01 00:00:00Z");
        assert_eq!(plain_date(951_782_400_000.0, true, false), "2000-02-29");
        assert_eq!(plain_date(-1.0, true, true), "1969-12-31 23:59:59Z");
    }
}

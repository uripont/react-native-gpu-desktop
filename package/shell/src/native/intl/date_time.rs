//! `Intl.DateTimeFormat` and `Intl.RelativeTimeFormat`.
//!
//! JavaScript chooses each field's width ("a short month, a long weekday").
//! ICU4X takes the set of fields and one length for all, which is what the
//! locales' own patterns are made for, so the length comes from the month
//! and the few fields that differ from it are replaced in the result.
//!
//! ICU4X can name time zones too ("Eastern Standard Time"), but the names
//! in every locale take 3 MB of the binary, more than all else here, so a
//! zone is its abbreviation in English and its offset otherwise.

use icu_calendar::Iso;
use icu_datetime::fieldsets::builder::{DateFields, FieldSetBuilder};
use icu_datetime::fieldsets::enums::CompositeDateTimeFieldSet;
use icu_datetime::input::{Date, DateTime, Time};
use icu_datetime::options::{Length, SubsecondDigits, TimePrecision, YearStyle};
use icu_datetime::preferences::HourCycle;
use icu_datetime::provider::names::DatetimeNamesMonthGregorianV1;
use icu_datetime::provider::semantic_skeletons::marker_attrs;
use icu_datetime::provider::Baked;
use icu_datetime::{DateTimeFormatter, DateTimeFormatterPreferences};
use icu_decimal::input::Decimal;
use icu_experimental::relativetime::options::Numeric;
use icu_experimental::relativetime::{RelativeTimeFormatter, RelativeTimeFormatterOptions};
use icu_locale_core::{subtags::language, Locale};
use icu_provider::prelude::*;
use jiff::tz;
use serde::Deserialize;

use super::{parse_locale, text, Parts};

/// Whether there is data for the language. Every language that has some
/// names its months; the others fall back to the unknown language, `und`.
pub(super) fn is_known(locale: &Locale) -> bool {
    if locale.id.language.is_unknown() {
        return false;
    }
    let wanted = DatetimeNamesMonthGregorianV1::make_locale(locale.into());
    let request = DataRequest {
        id: DataIdentifierBorrowed::for_marker_attributes_and_locale(marker_attrs::WIDE, &wanted),
        ..Default::default()
    };
    let found: Result<DataResponse<DatetimeNamesMonthGregorianV1>, _> = Baked.load(request);
    // No locale is reported when the wanted one was found itself.
    found.is_ok_and(|found| {
        let used = found.metadata.locale;
        used.is_none_or(|used| !used.language.is_unknown())
    })
}

/// The canonical spelling of a time zone's name, or `None` for no such zone.
pub(super) fn time_zone_name(name: &str) -> Option<String> {
    if let Some(offset) = parse_offset(name) {
        let (sign, minutes) = (if offset < 0 { '-' } else { '+' }, offset.abs() / 60);
        return Some(format!("{sign}{:02}:{:02}", minutes / 60, minutes % 60));
    }
    if ["utc", "gmt", "etc/utc", "etc/gmt"].contains(&name.to_ascii_lowercase().as_str()) {
        return Some("UTC".into());
    }
    let zone = tz::TimeZone::get(name).ok()?;
    Some(zone.iana_name().unwrap_or(name).to_string())
}

/// `+05:30`, `+0530` or `+05` in seconds.
fn parse_offset(name: &str) -> Option<i32> {
    let (sign, digits) = match name.as_bytes().first()? {
        b'+' => (1, &name[1..]),
        b'-' => (-1, &name[1..]),
        _ => return None,
    };
    let digits = digits.replace(':', "");
    if !matches!(digits.len(), 2 | 4) || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let hours: i32 = digits[..2].parse().ok()?;
    let minutes: i32 = digits[2..].parse().unwrap_or(0);
    (hours < 24 && minutes < 60).then_some(sign * (hours * 60 + minutes) * 60)
}

fn find_zone(name: &str) -> Result<tz::TimeZone, String> {
    if let Some(seconds) = parse_offset(name) {
        return Ok(tz::TimeZone::fixed(
            tz::Offset::from_seconds(seconds).map_err(text)?,
        ));
    }
    tz::TimeZone::get(name).map_err(|_| format!("Invalid time zone: {name}"))
}

/// The date and the time that clocks showed.
fn clock(local: &jiff::ZonedDateTime) -> Result<DateTime<Iso>, String> {
    let (date, time) = (local.date(), local.time());
    Ok(DateTime {
        date: Date::try_new_iso(
            date.year().into(),
            date.month().unsigned_abs(),
            date.day().unsigned_abs(),
        )
        .map_err(text)?,
        time: Time::try_new(
            time.hour().unsigned_abs(),
            time.minute().unsigned_abs(),
            time.second().unsigned_abs(),
            time.subsec_nanosecond().unsigned_abs(),
        )
        .map_err(text)?,
    })
}

/// "GMT", "GMT+5:30", or "GMT+05:30" as a long one.
fn offset_name(seconds: i32, long: bool) -> String {
    if seconds == 0 {
        return "GMT".into();
    }
    let sign = if seconds < 0 { '-' } else { '+' };
    let minutes = seconds.abs() / 60;
    let (hours, minutes) = (minutes / 60, minutes % 60);
    match (long, minutes) {
        (true, _) => format!("GMT{sign}{hours:02}:{minutes:02}"),
        (false, 0) => format!("GMT{sign}{hours}"),
        (false, _) => format!("GMT{sign}{hours}:{minutes:02}"),
    }
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct DateTimeConfig {
    locale: String,
    time_zone: String,
    /// `h11`, `h12`, `h23` or `h24`, when the app chooses.
    hour_cycle: Option<String>,
    date_style: Option<String>,
    time_style: Option<String>,
    weekday: Option<String>,
    era: Option<String>,
    year: Option<String>,
    month: Option<String>,
    day: Option<String>,
    hour: Option<String>,
    minute: Option<String>,
    second: Option<String>,
    fractional_second_digits: Option<u8>,
    time_zone_name: Option<String>,
}

fn is(field: &Option<String>, value: &str) -> bool {
    field.as_deref() == Some(value)
}

impl DateTimeConfig {
    /// The fields that `dateStyle` and `timeStyle` stand for.
    fn expand_styles(&mut self) {
        let some = |value: &str| Some(value.to_string());
        if let Some(style) = self.date_style.clone() {
            if style == "full" {
                self.weekday = some("long");
            }
            self.year = some(if style == "short" { "auto" } else { "numeric" });
            self.month = some(match style.as_str() {
                "full" | "long" => "long",
                "medium" => "short",
                _ => "numeric",
            });
            self.day = some("numeric");
        }
        if let Some(style) = self.time_style.clone() {
            self.hour = some("numeric");
            self.minute = some("2-digit");
            if style != "short" {
                self.second = some("2-digit");
            }
            self.time_zone_name = match style.as_str() {
                "full" => some("long"),
                "long" => some("short"),
                _ => None,
            };
        }
    }

    fn date_fields(&self) -> Option<DateFields> {
        use DateFields::*;
        let has = (
            self.year.is_some() || self.era.is_some(),
            self.month.is_some(),
            self.day.is_some(),
            self.weekday.is_some(),
        );
        // Sets no locale has a pattern for get the fields between too.
        Some(match has {
            (false, false, false, false) => return None,
            (false, false, false, true) => E,
            (false, false, true, false) => D,
            (false, false, true, true) => DE,
            (false, true, false, false) => M,
            (false, true, true, false) => MD,
            (false, true, _, true) => MDE,
            (true, false, false, false) => Y,
            (true, true, false, false) => YM,
            (true, _, true, false) => YMD,
            (true, _, _, true) => YMDE,
        })
    }

    fn length(&self) -> Length {
        match (self.month.as_deref(), self.weekday.as_deref()) {
            (Some("long"), _) | (None, Some("long")) => Length::Long,
            (Some("numeric" | "2-digit"), _) => Length::Short,
            _ => Length::Medium,
        }
    }

    fn time_precision(&self) -> Option<TimePrecision> {
        if let Some(digits) = self.fractional_second_digits {
            return Some(TimePrecision::Subsecond(match digits {
                1 => SubsecondDigits::S1,
                2 => SubsecondDigits::S2,
                _ => SubsecondDigits::S3,
            }));
        }
        if self.second.is_some() {
            Some(TimePrecision::Second)
        } else if self.minute.is_some() {
            Some(TimePrecision::Minute)
        } else {
            self.hour.as_ref().map(|_| TimePrecision::Hour)
        }
    }

    fn field_set(&self) -> Result<CompositeDateTimeFieldSet, String> {
        let mut fields = FieldSetBuilder::new();
        fields.length = Some(self.length());
        fields.date_fields = self.date_fields();
        if self.year.is_some() || self.era.is_some() {
            fields.year_style = Some(if self.era.is_some() {
                YearStyle::WithEra
            } else if is(&self.year, "numeric") {
                YearStyle::Full
            } else {
                YearStyle::Auto
            });
        }
        fields.time_precision = self.time_precision();
        fields.build_composite_datetime().map_err(text)
    }
}

type Formatter = DateTimeFormatter<CompositeDateTimeFieldSet>;

pub(super) struct DateTimeFormat {
    config: DateTimeConfig,
    zone: tz::TimeZone,
    english: bool,
    formatter: Formatter,
    /// The weekday alone, when its width is not the month's.
    weekday: Option<Formatter>,
}

impl DateTimeFormat {
    pub(super) fn new(mut config: DateTimeConfig) -> Result<Self, String> {
        config.expand_styles();
        let locale = parse_locale(&config.locale)?;
        let prefs = preferences(&locale, config.hour_cycle.as_deref());
        let formatter = Formatter::try_new(prefs, config.field_set()?).map_err(text)?;
        let weekday_length = match config.weekday.as_deref() {
            Some("long") => Length::Long,
            _ => Length::Medium,
        };
        let differs = config.weekday.is_some() && weekday_length != config.length();
        let weekday = differs
            .then(|| {
                let mut fields = FieldSetBuilder::new();
                fields.length = Some(weekday_length);
                fields.date_fields = Some(DateFields::E);
                Formatter::try_new(prefs, fields.build_composite_datetime().map_err(text)?)
                    .map_err(text)
            })
            .transpose()?;
        Ok(Self {
            zone: find_zone(&config.time_zone)?,
            english: locale.id.language == language!("en"),
            config,
            formatter,
            weekday,
        })
    }

    pub(super) fn format(&self, unix_ms: f64) -> Result<Parts, String> {
        let local = jiff::Timestamp::from_millisecond(unix_ms.floor() as i64)
            .map_err(|_| "Invalid time value")?
            .to_zoned_datetime(self.zone.clone());
        let when = clock(&local)?;
        let mut parts = Parts::of(&self.formatter.format(&when), "datetime")?;
        let weekday = self
            .weekday
            .as_ref()
            .map(|weekday| Parts::of(&weekday.format(&when), "datetime"))
            .transpose()?;
        for (kind, value) in &mut parts.0 {
            match *kind {
                "weekday" => {
                    if let Some(weekday) = &weekday {
                        *value = weekday.0.iter().map(|(_, text)| text.as_str()).collect();
                    }
                    if is(&self.config.weekday, "narrow") {
                        value.truncate(value.chars().next().map_or(0, char::len_utf8));
                    }
                }
                "month" => {
                    if is(&self.config.month, "narrow") {
                        value.truncate(value.chars().next().map_or(0, char::len_utf8));
                    } else if is(&self.config.month, "2-digit") {
                        two_digits(value);
                    }
                }
                "day" if is(&self.config.day, "2-digit") => two_digits(value),
                "hour" if is(&self.config.hour, "2-digit") => two_digits(value),
                "year" if is(&self.config.year, "2-digit") => {
                    let extra = value.chars().count().saturating_sub(2);
                    *value = value.chars().skip(extra).collect();
                }
                _ => {}
            }
        }
        let mut parts = split_fraction(self.without_unasked_hour(parts));
        if let Some(name) = &self.config.time_zone_name {
            parts.push(
                "literal",
                if self.config.hour.is_some() {
                    " "
                } else {
                    ", "
                },
            );
            parts.push("timeZoneName", &self.zone_name(name, &local));
        }
        Ok(parts)
    }

    fn zone_name(&self, style: &str, local: &jiff::ZonedDateTime) -> String {
        let info = self.zone.to_offset_info(local.timestamp());
        let abbreviation = info.abbreviation();
        let is_name = abbreviation.bytes().all(|b| b.is_ascii_alphabetic());
        if self.english && is_name && !style.ends_with("Offset") {
            return abbreviation.into();
        }
        offset_name(local.offset().seconds(), style.starts_with("long"))
    }

    /// "04:05" for minutes and seconds alone: patterns start at the hour.
    fn without_unasked_hour(&self, parts: Parts) -> Parts {
        let config = &self.config;
        if config.hour.is_some() || (config.minute.is_none() && config.second.is_none()) {
            return parts;
        }
        let first = if config.minute.is_some() {
            "minute"
        } else {
            "second"
        };
        let start = parts.0.iter().position(|(kind, _)| *kind == first);
        let end = parts
            .0
            .iter()
            .rposition(|(kind, _)| matches!(*kind, "minute" | "second"));
        match (start, end) {
            (Some(start), Some(end)) => {
                Parts(parts.0.into_iter().take(end + 1).skip(start).collect())
            }
            _ => parts,
        }
    }
}

fn preferences(locale: &Locale, hour_cycle: Option<&str>) -> DateTimeFormatterPreferences {
    let mut prefs = DateTimeFormatterPreferences::from(locale);
    prefs.hour_cycle = match hour_cycle {
        Some("h11") => Some(HourCycle::H11),
        Some("h12") => Some(HourCycle::H12),
        Some(_) => Some(HourCycle::H23),
        None => prefs.hour_cycle,
    };
    prefs
}

/// A zero before a lone digit, in the digits the text uses.
fn two_digits(value: &mut String) {
    let mut chars = value.chars();
    if let (Some(digit @ ('0'..='9' | '٠'..='٩' | '۰'..='۹')), None) = (chars.next(), chars.next())
    {
        // These blocks start at a multiple of 16.
        if let Some(zero) = char::from_u32(digit as u32 & !0xf) {
            value.insert(0, zero);
        }
    }
}

/// "05.123" is a second, a point and a fraction in JavaScript's parts.
fn split_fraction(parts: Parts) -> Parts {
    let mut out = Parts::default();
    for (kind, value) in parts.0 {
        let point = value.char_indices().find(|(_, c)| !c.is_numeric());
        match point {
            Some((at, point)) if kind == "second" => {
                out.push("second", &value[..at]);
                out.push("literal", &value[at..at + point.len_utf8()]);
                out.push("fractionalSecond", &value[at + point.len_utf8()..]);
            }
            _ => out.push(kind, &value),
        }
    }
    out
}

#[derive(Deserialize)]
pub(super) struct RelativeTimeConfig {
    locale: String,
    style: String,
    numeric: String,
    unit: String,
}

pub(super) struct RelativeTime(RelativeTimeFormatter);

impl RelativeTime {
    pub(super) fn new(config: RelativeTimeConfig) -> Result<Self, String> {
        let locale = parse_locale(&config.locale)?;
        let mut options = RelativeTimeFormatterOptions::default();
        options.numeric = Some(match config.numeric.as_str() {
            "auto" => Numeric::Auto,
            _ => Numeric::Always,
        });
        macro_rules! by_unit {
            ($($unit:literal: $long:ident $short:ident $narrow:ident,)*) => {
                match (config.unit.as_str(), config.style.as_str()) {
                    $(
                        ($unit, "short") => RelativeTimeFormatter::$short((&locale).into(), options),
                        ($unit, "narrow") => RelativeTimeFormatter::$narrow((&locale).into(), options),
                        ($unit, _) => RelativeTimeFormatter::$long((&locale).into(), options),
                    )*
                    (unit, _) => return Err(format!("Invalid unit argument for format(): {unit}")),
                }
            };
        }
        let formatter = by_unit! {
            "second": try_new_long_second try_new_short_second try_new_narrow_second,
            "minute": try_new_long_minute try_new_short_minute try_new_narrow_minute,
            "hour": try_new_long_hour try_new_short_hour try_new_narrow_hour,
            "day": try_new_long_day try_new_short_day try_new_narrow_day,
            "week": try_new_long_week try_new_short_week try_new_narrow_week,
            "month": try_new_long_month try_new_short_month try_new_narrow_month,
            "quarter": try_new_long_quarter try_new_short_quarter try_new_narrow_quarter,
            "year": try_new_long_year try_new_short_year try_new_narrow_year,
        };
        Ok(Self(formatter.map_err(text)?))
    }

    pub(super) fn format(&self, value: &str) -> Result<Parts, String> {
        let value = Decimal::try_from_str(value)
            .map_err(|_| "Invalid number argument for Intl.RelativeTimeFormat")?;
        Parts::of(&self.0.format(value), "decimal")
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{json, Value};

    use super::*;

    /// 22 December 2026, 12:04:05.678 UTC, a Tuesday.
    const WHEN: f64 = 1_797_941_045_678.0;

    fn parts(locale: &str, options: Value) -> Parts {
        let mut config = json!({ "locale": locale, "timeZone": "UTC" });
        for (name, value) in options.as_object().unwrap() {
            config[name] = value.clone();
        }
        let config = serde_json::from_value(config).unwrap();
        DateTimeFormat::new(config).unwrap().format(WHEN).unwrap()
    }

    fn format(locale: &str, options: Value) -> String {
        parts(locale, options)
            .text()
            .replace(['\u{a0}', '\u{202f}'], " ")
    }

    #[test]
    fn dates() {
        let numeric = json!({ "year": "numeric", "month": "numeric", "day": "numeric" });
        assert_eq!(format("en-US", numeric.clone()), "12/22/2026");
        assert_eq!(format("en-GB", numeric.clone()), "22/12/2026");
        assert_eq!(format("de-DE", numeric), "22.12.2026");
        for (options, text) in [
            (json!({ "dateStyle": "full" }), "Tuesday, December 22, 2026"),
            (json!({ "dateStyle": "medium" }), "Dec 22, 2026"),
            (json!({ "dateStyle": "short" }), "12/22/26"),
            (json!({ "month": "long" }), "December"),
            (json!({ "month": "short", "day": "numeric" }), "Dec 22"),
            (
                json!({ "month": "long", "year": "numeric" }),
                "December 2026",
            ),
            (json!({ "weekday": "short" }), "Tue"),
            (json!({ "weekday": "narrow" }), "T"),
            (
                json!({ "weekday": "long", "month": "short", "day": "numeric" }),
                "Tuesday, Dec 22",
            ),
            (
                json!({ "weekday": "short", "month": "long", "day": "numeric" }),
                "Tue, December 22",
            ),
            (json!({ "year": "numeric" }), "2026"),
            (
                json!({ "year": "2-digit", "month": "2-digit", "day": "2-digit" }),
                "12/22/26",
            ),
        ] {
            assert_eq!(format("en-US", options.clone()), text, "{options}");
        }
    }

    #[test]
    fn times() {
        for (options, text) in [
            (
                json!({ "hour": "numeric", "minute": "2-digit" }),
                "12:04 PM",
            ),
            (
                json!({ "hour": "2-digit", "minute": "2-digit", "timeZone": "Asia/Tokyo" }),
                "09:04 PM",
            ),
            (
                json!({ "hour": "numeric", "minute": "2-digit", "hourCycle": "h23", "timeZone": "Asia/Tokyo" }),
                "21:04",
            ),
            (json!({ "timeStyle": "medium" }), "12:04:05 PM"),
            (json!({ "minute": "2-digit", "second": "2-digit" }), "04:05"),
            (
                json!({ "dateStyle": "medium", "timeStyle": "short" }),
                "Dec 22, 2026, 12:04 PM",
            ),
            (
                json!({ "timeStyle": "short", "timeZone": "+05:30" }),
                "5:34 PM",
            ),
            (
                json!({ "timeStyle": "long", "timeZone": "America/New_York" }),
                "7:04:05 AM EST",
            ),
            (
                json!({ "timeStyle": "full", "timeZone": "America/New_York" }),
                "7:04:05 AM EST",
            ),
        ] {
            assert_eq!(format("en-US", options.clone()), text, "{options}");
        }
        assert_eq!(format("de-DE", json!({ "timeStyle": "short" })), "12:04");
        let india = |style: &str| json!({ "hour": "numeric", "timeZone": "Asia/Kolkata", "timeZoneName": style });
        assert_eq!(format("de-DE", india("short")), "17 Uhr GMT+5:30");
        assert_eq!(format("en-US", india("longOffset")), "5 PM GMT+05:30");
        let kinds: Vec<_> = parts(
            "en-US",
            json!({ "second": "numeric", "fractionalSecondDigits": 3 }),
        )
        .0
        .into_iter()
        .map(|(kind, _)| kind)
        .collect();
        assert_eq!(kinds, ["second", "literal", "fractionalSecond"]);
    }

    #[test]
    fn known_languages() {
        let known = |tag: &str| is_known(&parse_locale(tag).unwrap());
        assert!(known("en-US") && known("en") && known("de-AT") && known("ja"));
        assert!(!known("tlh") && !known("und"));
    }

    #[test]
    fn zones_have_one_spelling() {
        assert_eq!(
            time_zone_name("europe/madrid").as_deref(),
            Some("Europe/Madrid")
        );
        assert_eq!(time_zone_name("Etc/UTC").as_deref(), Some("UTC"));
        assert_eq!(time_zone_name("-0330").as_deref(), Some("-03:30"));
        assert_eq!(time_zone_name("Mars/Olympus"), None);
    }

    #[test]
    fn relative_times() {
        let format = |value: &str, unit: &str, numeric: &str, style: &str| {
            let config =
                json!({ "locale": "en", "style": style, "numeric": numeric, "unit": unit });
            let format = RelativeTime::new(serde_json::from_value(config).unwrap()).unwrap();
            format.format(value).unwrap().text()
        };
        assert_eq!(format("-1", "day", "auto", "long"), "yesterday");
        assert_eq!(format("-1", "day", "always", "long"), "1 day ago");
        assert_eq!(format("3", "hour", "always", "short"), "in 3 hr.");
    }
}

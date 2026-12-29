//! `Intl.NumberFormat` and `Intl.PluralRules`.

use icu_decimal::input::{Decimal, SignDisplay};
use icu_decimal::options::{DecimalFormatterOptions, GroupingStrategy};
use icu_decimal::{CompactDecimalFormatter, DecimalFormatter};
use icu_experimental::dimension::currency::formatter::CurrencyFormatter;
use icu_experimental::dimension::currency::options::{CurrencyFormatterOptions, CurrencyUsage};
use icu_experimental::dimension::percent::formatter::PercentFormatter;
use icu_locale_core::preferences::extensions::unicode::keywords::CurrencyType;
use icu_plurals::{PluralCategory, PluralRuleType, PluralRules};
use serde::Deserialize;

use super::{parse_locale, text, Parts};

/// How many digits to write: `minimumFractionDigits` and its relatives,
/// already resolved.
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Digits {
    minimum_integer_digits: i16,
    minimum_fraction_digits: i16,
    maximum_fraction_digits: i16,
    /// Significant digits win over the fraction's when they are set.
    minimum_significant_digits: Option<i16>,
    maximum_significant_digits: Option<i16>,
}

impl Digits {
    fn round(&self, mut value: Decimal) -> Decimal {
        value.absolute.trim_end();
        value.absolute.trim_start();
        // The position of the last digit to keep, and of the last to fill.
        let (last, fill) = match (
            self.minimum_significant_digits,
            self.maximum_significant_digits,
        ) {
            (Some(min), Some(max)) => {
                let first = value.absolute.nonzero_magnitude_start();
                // 9.99 with two digits is 10, whose first digit moved.
                let rounded = half_expand(value.clone(), first - max + 1);
                let first = rounded.absolute.nonzero_magnitude_start();
                (first - max + 1, first - min + 1)
            }
            _ => (-self.maximum_fraction_digits, -self.minimum_fraction_digits),
        };
        let mut value = half_expand(value, last);
        value.absolute.trim_end();
        value.absolute.pad_end(fill.min(0));
        value.absolute.pad_start(self.minimum_integer_digits);
        value
    }
}

/// Rounds away from zero from the middle, as the specification does.
fn half_expand(mut value: Decimal, position: i16) -> Decimal {
    use fixed_decimal::UnsignedRoundingMode::HalfExpand;
    value.absolute.round_with_mode(position, HalfExpand);
    value
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct NumberConfig {
    locale: String,
    style: String,
    currency: Option<String>,
    currency_display: Option<String>,
    currency_sign: Option<String>,
    notation: String,
    compact_display: Option<String>,
    sign_display: String,
    use_grouping: String,
    /// `null` for a compact number's default: two digits, or the integer.
    digits: Option<Digits>,
}

/// What surrounds the digits.
enum Around {
    Nothing,
    Percent(PercentFormatter<DecimalFormatter>),
    Currency(CurrencyFormatter<DecimalFormatter>),
    Compact(CompactDecimalFormatter),
    CompactCurrency(
        Box<CurrencyFormatter<CompactDecimalFormatter>>,
        Box<CompactDecimalFormatter>,
    ),
}

pub(super) struct NumberFormat {
    digits: Option<Digits>,
    sign: SignDisplay,
    decimal: DecimalFormatter,
    around: Around,
}

impl NumberFormat {
    pub(super) fn new(config: NumberConfig) -> Result<Self, String> {
        let locale = parse_locale(&config.locale)?;
        let compact = config.notation == "compact";
        let long = config.compact_display.as_deref() == Some("long");
        let grouping = DecimalFormatterOptions::from(match config.use_grouping.as_str() {
            "false" => GroupingStrategy::Never,
            "always" => GroupingStrategy::Always,
            "min2" => GroupingStrategy::Min2,
            _ => GroupingStrategy::Auto,
        });
        let compact_formatter = || {
            if long {
                CompactDecimalFormatter::try_new_long((&locale).into(), grouping.into())
            } else {
                CompactDecimalFormatter::try_new_short((&locale).into(), grouping.into())
            }
            .map_err(text)
        };
        let around = match config.style.as_str() {
            "percent" => Around::Percent(
                PercentFormatter::try_new((&locale).into(), Default::default()).map_err(text)?,
            ),
            "currency" => {
                let code = config.currency.as_deref().unwrap_or_default();
                let code = code.to_ascii_lowercase();
                let code = CurrencyType::try_from_str(&code)
                    .map_err(|_| format!("Invalid currency code: {code}"))?;
                let display = config.currency_display.as_deref().unwrap_or("symbol");
                let mut options = CurrencyFormatterOptions::default();
                if config.currency_sign.as_deref() == Some("accounting") {
                    options.usage = CurrencyUsage::Accounting;
                }
                let prefs = (&locale).into();
                if compact {
                    type Of = CurrencyFormatter<CompactDecimalFormatter>;
                    let formatter = match (display, long) {
                        ("code", false) => Of::try_new_compact_code(prefs, code, options),
                        ("code", true) => Of::try_new_compact_long_code(prefs, code, options),
                        ("name", false) => Of::try_new_compact_name(prefs, code),
                        ("name", true) => Of::try_new_compact_long_name(prefs, code),
                        ("narrowSymbol", false) => {
                            Of::try_new_compact_symbol_narrow(prefs, code, options)
                        }
                        ("narrowSymbol", true) => {
                            Of::try_new_compact_long_symbol_narrow(prefs, code, options)
                        }
                        (_, false) => Of::try_new_compact_symbol(prefs, code, options),
                        (_, true) => Of::try_new_compact_long_symbol(prefs, code, options),
                    };
                    Around::CompactCurrency(
                        Box::new(formatter.map_err(text)?),
                        Box::new(compact_formatter()?),
                    )
                } else {
                    type Of = CurrencyFormatter<DecimalFormatter>;
                    let formatter = match display {
                        "code" => Of::try_new_code(prefs, code, options),
                        "name" => Of::try_new_name(prefs, code),
                        "narrowSymbol" => Of::try_new_symbol_narrow(prefs, code, options),
                        _ => Of::try_new_symbol(prefs, code, options),
                    };
                    Around::Currency(formatter.map_err(text)?)
                }
            }
            _ if compact => Around::Compact(compact_formatter()?),
            _ => Around::Nothing,
        };
        Ok(Self {
            digits: config.digits,
            sign: match config.sign_display.as_str() {
                "always" => SignDisplay::Always,
                "never" => SignDisplay::Never,
                "exceptZero" => SignDisplay::ExceptZero,
                "negative" => SignDisplay::Negative,
                _ => SignDisplay::Auto,
            },
            decimal: DecimalFormatter::try_new((&locale).into(), grouping).map_err(text)?,
            around,
        })
    }

    /// Formats a number written as JavaScript does.
    pub(super) fn format(&self, value: &str) -> Result<Parts, String> {
        let not_finite = match value.trim_start_matches('-') {
            "NaN" => Some(("nan", "NaN")),
            "Infinity" => Some(("infinity", "∞")),
            _ => None,
        };
        let mut number = match not_finite {
            // Only the sign counts, and the words around it.
            Some(_) => Decimal::from(if value.starts_with('-') { -1 } else { 1 }),
            None => Decimal::try_from_str(value).map_err(|_| format!("{value} is not a number"))?,
        };
        if matches!(self.around, Around::Percent(_)) && not_finite.is_none() {
            number.absolute.multiply_pow10(2);
        }
        let (digits, exponent) = match &self.around {
            Around::Compact(compact) => self.compact_digits(compact, &number),
            Around::CompactCurrency(_, compact) => self.compact_digits(compact, &number),
            _ => (self.round(number.clone()), 0),
        };
        let mut digits = digits;
        digits.apply_sign_display(self.sign);
        let mut whole = digits.clone();
        whole.absolute.multiply_pow10(i16::from(exponent));

        let kind;
        let pattern = match &self.around {
            Around::Nothing => {
                kind = "literal";
                Parts::of(&self.decimal.format(&digits), "decimal")
            }
            Around::Percent(percent) => {
                kind = "percentSign";
                Parts::of(&percent.format(&digits), "decimal")
            }
            Around::Currency(currency) => {
                kind = "currency";
                Parts::of(&currency.format_fixed_decimal(&whole), "decimal")
            }
            Around::CompactCurrency(currency, _) => {
                kind = "currency";
                Parts::of(&currency.format_fixed_decimal(&whole), "decimal")
            }
            Around::Compact(compact) => {
                kind = "compact";
                Parts::of(
                    &compact
                        .format_with_exponent(&digits, exponent)
                        .map_err(text)?,
                    "decimal",
                )
            }
        }?;
        // A currency's formatter chooses its own number of digits, so only
        // what it writes around them is used.
        digits.sign = fixed_decimal::Sign::None;
        if let (Around::Percent(_), Some((kind, text))) = (&self.around, not_finite) {
            // Its one digit is not marked as such.
            let pattern: String = pattern.0.into_iter().map(|(_, text)| text).collect();
            let (before, after) = pattern
                .split_once(char::is_numeric)
                .unwrap_or(("", &pattern));
            let mut out = Parts::default();
            out.push("literal", before);
            out.push(kind, text);
            out.push("percentSign", after);
            return Ok(out);
        }
        let digits = match not_finite {
            Some((kind, text)) => Parts(vec![(kind, text.into())]),
            None => Parts::of(&self.decimal.format(&digits), "decimal")?,
        };
        Ok(replace_digits(pattern, digits, kind))
    }

    fn round(&self, value: Decimal) -> Decimal {
        match &self.digits {
            Some(digits) => digits.round(value),
            // Two digits, or the integer when it has more.
            None => {
                let mut value = value;
                value.absolute.trim_start();
                let first = value.absolute.nonzero_magnitude_start();
                let mut value = half_expand(value, (first - 1).min(0));
                value.absolute.trim_end();
                value
            }
        }
    }

    /// 1234 as 1.2 and 3, for "1.2K".
    fn compact_digits(&self, compact: &CompactDecimalFormatter, value: &Decimal) -> (Decimal, u8) {
        let scaled = |exponent: u8| {
            let mut value = value.clone();
            value.absolute.multiply_pow10(-i16::from(exponent));
            self.round(value)
        };
        let magnitude = |value: &Decimal| value.absolute.nonzero_magnitude_start();
        let exponent = compact.compact_exponent_for_magnitude(magnitude(value));
        let digits = scaled(exponent);
        // 999,999 rounds to 1000K, which is 1M.
        let after =
            compact.compact_exponent_for_magnitude(magnitude(&digits) + i16::from(exponent));
        if after == exponent {
            (digits, exponent)
        } else {
            (scaled(after), after)
        }
    }
}

/// `pattern` with other digits, and with a type for the words around them.
fn replace_digits(pattern: Parts, digits: Parts, kind: &'static str) -> Parts {
    let is_digits =
        |kind: &&'static str| matches!(*kind, "integer" | "group" | "decimal" | "fraction");
    let start = pattern.0.iter().position(|(kind, _)| is_digits(kind));
    let end = pattern.0.iter().rposition(|(kind, _)| is_digits(kind));
    let mut out = Parts::default();
    for (i, (part, value)) in pattern.0.into_iter().enumerate() {
        if start == Some(i) {
            for (part, value) in &digits.0 {
                out.push(part, value);
            }
        }
        if start.is_some_and(|start| i >= start) && end.is_some_and(|end| i <= end) {
            continue;
        }
        if part != "literal" {
            out.push(part, &value);
            continue;
        }
        // Spaces and the marks of right-to-left scripts belong to no part.
        let blank = |c: char| c.is_whitespace() || "\u{200e}\u{200f}\u{61c}".contains(c);
        let words = value.trim_start_matches(blank);
        let (before, words) = value.split_at(value.len() - words.len());
        let (words, after) = words.split_at(words.trim_end_matches(blank).len());
        out.push("literal", before);
        out.push(kind, words);
        out.push("literal", after);
    }
    out
}

#[derive(Deserialize)]
pub(super) struct PluralConfig {
    locale: String,
    r#type: String,
    digits: Digits,
}

pub(super) struct Plurals {
    rules: PluralRules,
    digits: Digits,
}

impl Plurals {
    pub(super) fn new(config: PluralConfig) -> Result<Self, String> {
        let kind = match config.r#type.as_str() {
            "ordinal" => PluralRuleType::Ordinal,
            _ => PluralRuleType::Cardinal,
        };
        let locale = parse_locale(&config.locale)?;
        Ok(Self {
            rules: PluralRules::try_new((&locale).into(), kind.into()).map_err(text)?,
            digits: config.digits,
        })
    }

    pub(super) fn category(&self, value: &str) -> Result<&'static str, String> {
        // NaN and the infinities have the general form.
        Ok(match Decimal::try_from_str(value) {
            Ok(value) => name(self.rules.category_for(&self.digits.round(value))),
            Err(_) => "other",
        })
    }

    pub(super) fn categories(&self) -> Vec<&'static str> {
        self.rules.categories().map(name).collect()
    }
}

fn name(category: PluralCategory) -> &'static str {
    match category {
        PluralCategory::Zero => "zero",
        PluralCategory::One => "one",
        PluralCategory::Two => "two",
        PluralCategory::Few => "few",
        PluralCategory::Many => "many",
        PluralCategory::Other => "other",
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{json, Value};

    use super::*;

    fn format(value: &str, options: Value) -> String {
        let mut config = json!({
            "locale": "en-US", "style": "decimal", "notation": "standard",
            "signDisplay": "auto", "useGrouping": "auto", "digits": digits(0, 3),
        });
        for (name, value) in options.as_object().unwrap() {
            config[name] = value.clone();
        }
        let config = serde_json::from_value(config).unwrap();
        let text = NumberFormat::new(config)
            .unwrap()
            .format(value)
            .unwrap()
            .text();
        // CLDR's no-break spaces, easier to read.
        text.replace(['\u{a0}', '\u{202f}'], " ")
    }

    fn digits(min: u8, max: u8) -> Value {
        json!({ "minimumIntegerDigits": 1, "minimumFractionDigits": min, "maximumFractionDigits": max })
    }

    #[test]
    fn decimals() {
        assert_eq!(format("1234567.891", json!({})), "1,234,567.891");
        assert_eq!(
            format("1234567.891", json!({ "locale": "de-DE" })),
            "1.234.567,891"
        );
        assert_eq!(
            format("1234567.5", json!({ "locale": "fr-FR" })),
            "1 234 567,5"
        );
        assert_eq!(format("1234567", json!({ "locale": "en-IN" })), "12,34,567");
        assert_eq!(format("1234", json!({ "useGrouping": "false" })), "1234");
        assert_eq!(format("1.005", json!({ "digits": digits(2, 2) })), "1.01");
        assert_eq!(
            format("1e21", json!({ "useGrouping": "false" })),
            "1000000000000000000000"
        );
        assert_eq!(format("0", json!({ "digits": digits(2, 2) })), "0.00");
        assert_eq!(format("-0.4", json!({ "digits": digits(0, 0) })), "-0");
        assert_eq!(format("NaN", json!({})), "NaN");
        assert_eq!(format("NaN", json!({ "style": "percent" })), "NaN%");
        assert_eq!(format("-Infinity", json!({ "style": "percent" })), "-∞%");
        assert_eq!(format("-Infinity", json!({})), "-∞");
        assert_eq!(format("5", json!({ "signDisplay": "always" })), "+5");
        let significant = json!({ "digits": {
            "minimumIntegerDigits": 1, "minimumFractionDigits": 0, "maximumFractionDigits": 0,
            "minimumSignificantDigits": 3, "maximumSignificantDigits": 3,
        } });
        assert_eq!(format("123456", significant.clone()), "123,000");
        assert_eq!(format("9.999", significant.clone()), "10.0");
        assert_eq!(format("0.5", significant), "0.500");
    }

    #[test]
    fn percent_and_currency() {
        let percent = json!({ "style": "percent", "digits": digits(0, 0) });
        assert_eq!(format("0.256", percent), "26%");
        let german = json!({ "style": "percent", "digits": digits(0, 0), "locale": "de" });
        assert_eq!(format("0.256", german), "26 %");

        let currency = |locale: &str, code: &str, display: &str, max: u8| {
            json!({
                "style": "currency", "locale": locale, "currency": code,
                "currencyDisplay": display, "digits": digits(max, max),
            })
        };
        assert_eq!(
            format("1234.5", currency("en-US", "USD", "symbol", 2)),
            "$1,234.50"
        );
        assert_eq!(
            format("1234.5", currency("en-US", "USD", "symbol", 0)),
            "$1,235"
        );
        assert_eq!(
            format("-1234.5", currency("en-US", "USD", "symbol", 2)),
            "-$1,234.50"
        );
        assert_eq!(
            format("1234.5", currency("de-DE", "EUR", "symbol", 2)),
            "1.234,50 €"
        );
        assert_eq!(
            format("1234", currency("ja-JP", "JPY", "symbol", 0)),
            "￥1,234"
        );
        assert_eq!(
            format("1234.5", currency("en-US", "EUR", "code", 2)),
            "EUR 1,234.50"
        );
        assert_eq!(
            format("2", currency("en-US", "USD", "name", 2)),
            "2.00 US dollars"
        );
        let mut accounting = currency("en-US", "USD", "symbol", 2);
        accounting["currencySign"] = "accounting".into();
        assert_eq!(format("-5", accounting), "($5.00)");
    }

    #[test]
    fn compact_numbers() {
        let compact = json!({ "notation": "compact", "digits": null, "useGrouping": "min2" });
        for (value, text) in [
            ("0", "0"),
            ("7.25", "7.3"),
            ("999", "999"),
            ("1234", "1.2K"),
            ("15127", "15K"),
            ("999999", "1M"),
            ("1500000", "1.5M"),
            ("-2500", "-2.5K"),
        ] {
            assert_eq!(format(value, compact.clone()), text);
        }
        let mut long = compact.clone();
        long["compactDisplay"] = "long".into();
        assert_eq!(format("1234", long), "1.2 thousand");
        let mut exact = compact.clone();
        exact["digits"] = digits(2, 2);
        assert_eq!(format("1234", exact), "1.23K");
        let mut dollars = compact;
        dollars["style"] = "currency".into();
        dollars["currency"] = "USD".into();
        assert_eq!(format("1234567", dollars), "$1.2M");
    }

    #[test]
    fn parts_name_the_sign_and_the_symbol() {
        let config = json!({
            "locale": "de-DE", "style": "currency", "currency": "EUR", "notation": "standard",
            "signDisplay": "auto", "useGrouping": "auto", "digits": digits(2, 2),
        });
        let format = NumberFormat::new(serde_json::from_value(config).unwrap()).unwrap();
        let kinds: Vec<_> = format
            .format("-1234.5")
            .unwrap()
            .0
            .into_iter()
            .map(|p| p.0)
            .collect();
        assert_eq!(
            kinds,
            [
                "minusSign",
                "integer",
                "group",
                "integer",
                "decimal",
                "fraction",
                "literal",
                "currency"
            ]
        );
    }

    #[test]
    fn plurals() {
        let rules = |locale: &str, kind: &str| {
            let config = json!({ "locale": locale, "type": kind, "digits": digits(0, 3) });
            Plurals::new(serde_json::from_value(config).unwrap()).unwrap()
        };
        assert_eq!(rules("en", "cardinal").category("1"), Ok("one"));
        assert_eq!(rules("en", "ordinal").category("22"), Ok("two"));
        assert_eq!(rules("pl", "cardinal").category("5"), Ok("many"));
        assert_eq!(rules("en", "cardinal").category("NaN"), Ok("other"));
        assert_eq!(rules("en", "cardinal").categories().len(), 2);
    }
}

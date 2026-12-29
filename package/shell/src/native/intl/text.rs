//! `Intl.Collator` and `Intl.ListFormat`.

use icu_collator::options::{AlternateHandling, CaseLevel, CollatorOptions, Strength};
use icu_collator::preferences::{CollationCaseFirst, CollationNumericOrdering};
use icu_collator::{Collator, CollatorBorrowed, CollatorPreferences};
use icu_list::options::{ListFormatterOptions, ListLength};
use icu_list::ListFormatter;
use serde::Deserialize;

use super::{parse_locale, text, Parts};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct CollatorConfig {
    locale: String,
    sensitivity: String,
    ignore_punctuation: bool,
    numeric: bool,
    case_first: String,
}

pub(super) struct Collation(CollatorBorrowed<'static>);

impl Collation {
    pub(super) fn new(config: CollatorConfig) -> Result<Self, String> {
        let mut prefs = CollatorPreferences::from(&parse_locale(&config.locale)?);
        if config.numeric {
            prefs.numeric_ordering = Some(CollationNumericOrdering::True);
        }
        prefs.case_first = match config.case_first.as_str() {
            "upper" => Some(CollationCaseFirst::Upper),
            "lower" => Some(CollationCaseFirst::Lower),
            _ => prefs.case_first,
        };
        let mut options = CollatorOptions::default();
        let (strength, case) = match config.sensitivity.as_str() {
            "base" => (Strength::Primary, CaseLevel::Off),
            "accent" => (Strength::Secondary, CaseLevel::Off),
            "case" => (Strength::Primary, CaseLevel::On),
            _ => (Strength::Tertiary, CaseLevel::Off),
        };
        options.strength = Some(strength);
        options.case_level = Some(case);
        if config.ignore_punctuation {
            options.alternate_handling = Some(AlternateHandling::Shifted);
        }
        Ok(Self(Collator::try_new(prefs, options).map_err(text)?))
    }

    pub(super) fn compare(&self, left: &str, right: &str) -> i32 {
        self.0.compare(left, right) as i32
    }
}

#[derive(Deserialize)]
pub(super) struct ListConfig {
    locale: String,
    r#type: String,
    style: String,
}

pub(super) struct List(ListFormatter);

impl List {
    pub(super) fn new(config: ListConfig) -> Result<Self, String> {
        let locale = parse_locale(&config.locale)?;
        let options = ListFormatterOptions::default().with_length(match config.style.as_str() {
            "short" => ListLength::Short,
            "narrow" => ListLength::Narrow,
            _ => ListLength::Wide,
        });
        let formatter = match config.r#type.as_str() {
            "disjunction" => ListFormatter::try_new_or((&locale).into(), options),
            "unit" => ListFormatter::try_new_unit((&locale).into(), options),
            _ => ListFormatter::try_new_and((&locale).into(), options),
        };
        Ok(Self(formatter.map_err(text)?))
    }

    pub(super) fn format(&self, items: &[&str]) -> Parts {
        // Writing to a string does not fail.
        Parts::of(&self.0.format(items.iter()), "list").unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn sorting_follows_the_options() {
        let compare = |locale: &str, sensitivity: &str, numeric: bool, a: &str, b: &str| {
            let config = json!({
                "locale": locale, "sensitivity": sensitivity, "numeric": numeric,
                "ignorePunctuation": false, "caseFirst": "false",
            });
            let collator = Collation::new(serde_json::from_value(config).unwrap()).unwrap();
            collator.compare(a, b).signum()
        };
        assert_eq!(compare("en", "variant", false, "a", "B"), -1);
        assert_eq!(compare("en", "base", false, "a", "Á"), 0);
        assert_eq!(compare("en", "accent", false, "a", "A"), 0);
        assert_eq!(compare("en", "accent", false, "a", "á"), -1);
        assert_eq!(compare("en", "case", false, "a", "á"), 0);
        assert_ne!(compare("en", "case", false, "a", "A"), 0);
        assert_eq!(compare("en", "variant", true, "item 10", "item 9"), 1);
        assert_eq!(compare("de", "variant", false, "ä", "z"), -1);
        assert_eq!(compare("sv", "variant", false, "ä", "z"), 1);
    }

    #[test]
    fn lists() {
        let format = |locale: &str, kind: &str, items: &[&str]| {
            let config = json!({ "locale": locale, "type": kind, "style": "long" });
            let list = List::new(serde_json::from_value(config).unwrap()).unwrap();
            list.format(items)
        };
        assert_eq!(
            format("en", "conjunction", &["a", "b", "c"]).text(),
            "a, b, and c"
        );
        assert_eq!(format("es", "disjunction", &["7", "8"]).text(), "7 u 8");
        assert_eq!(
            format("en", "conjunction", &["a", "b"]).0,
            [
                ("element", "a".into()),
                ("literal", " and ".into()),
                ("element", "b".into())
            ]
        );
    }
}

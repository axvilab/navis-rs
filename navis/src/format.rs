//! Locale-aware formatting of numbers, money, dates and relative times, on
//! [ICU4X](https://github.com/unicode-org/icu4x) and its CLDR data: `1,234.50` in English
//! is `1 234,50` in Ukrainian, and "3 hours ago" is "3 години тому".
//!
//! Formatters are built on first use and only for the language of the page.

use std::cell::OnceCell;
use std::collections::HashMap;

use fixed_decimal::Decimal;
use icu_calendar::Iso;
use icu_calendar::types::Weekday as IcuWeekday;
use icu_calendar::week::WeekInformation;
use icu_datetime::DateTimeFormatter;
use icu_datetime::fieldsets::{T, YMD, YMDT};
use icu_datetime::input::{Date, DateTime as IcuDateTime, Time};
use icu_decimal::DecimalFormatter;
use icu_decimal::options::DecimalFormatterOptions;
use icu_experimental::dimension::currency::CurrencyType;
use icu_experimental::dimension::currency::formatter::CurrencyFormatter;
use icu_experimental::dimension::currency::options::CurrencyFormatterOptions;
use icu_experimental::relativetime::options::Numeric;
use icu_experimental::relativetime::{RelativeTimeFormatter, RelativeTimeFormatterOptions};
use icu_locale::Locale;
use laravel::time::civil;
use laravel::time::{Timestamp, Weekday};
use writeable::Writeable;

use crate::Language;

/// Formats values for one language. Cheap to create; each formatter is built when
/// first needed.
pub struct Formats {
    locale: Locale,
    decimal: OnceCell<Option<DecimalFormatter>>,
    date: OnceCell<Option<DateTimeFormatter<YMD>>>,
    /// Without seconds, then with them.
    date_time: [OnceCell<Option<DateTimeFormatter<YMDT>>>; 2],
    time: [OnceCell<Option<DateTimeFormatter<T>>>; 2],
    currencies: std::cell::RefCell<HashMap<String, Option<std::rc::Rc<CurrencyFormatter<DecimalFormatter>>>>>,
}

/// The unit "N … ago" is counted in.
#[derive(Clone, Copy)]
enum Unit {
    Second,
    Minute,
    Hour,
    Day,
    Month,
    Year,
}

impl Formats {
    /// Formats for `lang`, such as `uk` or `pt_BR`; an unknown code falls back to the root locale.
    pub fn new(lang: &str) -> Self {
        Self {
            locale: Language::custom(lang).tag().parse().unwrap_or(Locale::UNKNOWN),
            decimal: OnceCell::new(),
            date: OnceCell::new(),
            date_time: [OnceCell::new(), OnceCell::new()],
            time: [OnceCell::new(), OnceCell::new()],
            currencies: std::cell::RefCell::new(HashMap::new()),
        }
    }

    /// `value` with grouping separators and exactly `decimals` digits after the
    /// decimal separator (rounded half-even, as CLDR does).
    pub fn number(&self, value: f64, decimals: u8) -> String {
        self.number_between(value, decimals, decimals)
    }

    /// `count` of something, with grouping separators.
    pub(crate) fn count(&self, count: usize) -> String {
        self.number(count as f64, 0)
    }

    /// `value` with grouping separators and between `min` and `max` decimals: rounded
    /// to `max`, then trailing zeros dropped down to `min`.
    pub fn number_between(&self, value: f64, min: u8, max: u8) -> String {
        let Some(decimal) = to_decimal_between(value, min, max) else {
            return value.to_string();
        };
        self.decimal
            .get_or_init(|| DecimalFormatter::try_new((&self.locale).into(), DecimalFormatterOptions::default()).ok())
            .as_ref()
            .map_or_else(
                || value.to_string(),
                |formatter| formatter.format(&decimal).write_to_string().into_owned(),
            )
    }

    /// An amount of money in `currency` (an ISO 4217 code such as `USD`), with the
    /// language's symbol placement and separators and the currency's own number of
    /// decimals from CLDR: `¥1,234`, `$1.50`, `BHD 1.234`.
    pub fn money(&self, amount: f64, currency: &str) -> String {
        self.money_with_decimals(amount, currency, None)
    }

    /// Money as [`money`](Self::money), with exactly `decimals` decimals when given,
    /// such as none for whole amounts: `$1,235`.
    ///
    /// ICU4X always shows a currency's own decimals, so the amount is put into the
    /// language's pattern for the currency (taken from formatting one unit, `$1.00`,
    /// `1,00 ₴`) in place of that unit; when the pattern cannot be told, the
    /// currency's own decimals are kept.
    pub fn money_with_decimals(&self, amount: f64, currency: &str, decimals: Option<u8>) -> String {
        let Some(places) = decimals else {
            return self.currency(amount, currency);
        };
        // The pattern of the sign the amount has, with one unit in it.
        let unit = if amount.is_sign_negative() && amount != 0.0 {
            -1.0
        } else {
            1.0
        };
        let pattern = self.currency(unit, currency);
        let one = self.currency_unit_number(currency);
        let ours = self.number(amount.abs(), places);
        match one {
            Some(one) if pattern.matches(&one).count() == 1 => pattern.replacen(&one, &ours, 1),
            _ => self.currency(amount, currency),
        }
    }

    /// How many digits `currency` has after its decimal point, from CLDR: 2 for USD, none for
    /// JPY, 3 for BHD. Two when the currency is unknown.
    pub fn currency_digits(&self, currency: &str) -> u32 {
        self.currency_unit_number(currency).map_or(2, |one| {
            one.chars().filter(char::is_ascii_digit).count().saturating_sub(1) as u32
        })
    }

    /// The language's decimal separator: `.` in English, `,` in Ukrainian.
    pub fn decimal_separator(&self) -> char {
        self.number(1.5, 1).chars().find(|c| !c.is_ascii_digit()).unwrap_or('.')
    }

    /// What a box to type an amount of `currency` in has before and after it: the currency's
    /// ISO code, which no one misreads while typing, on the side the language writes the
    /// currency: (`USD`, ``) in English, (``, `USD`) in Ukrainian and German.
    pub fn currency_affixes(&self, currency: &str) -> (String, String) {
        let pattern = self.currency(1.0, currency);
        let code = currency.trim().to_uppercase();
        let before = self
            .currency_unit_number(currency)
            .filter(|one| pattern.matches(one.as_str()).count() == 1)
            .and_then(|one| pattern.split_once(&one).map(|(before, _)| !before.trim().is_empty()))
            .unwrap_or(false);
        if before {
            (code, String::new())
        } else {
            (String::new(), code)
        }
    }

    /// How "1" looks in `currency`'s own decimals, as the currency formatter writes it.
    fn currency_unit_number(&self, currency: &str) -> Option<String> {
        let shown = self.currency(1.0, currency);
        // The digits of the currency's decimals: the text after the last digit "1",
        // up to where digits stop.
        let at = shown.find('1')?;
        let tail: String = shown[at..]
            .chars()
            .take_while(|c| !c.is_alphabetic() && !c.is_whitespace() && *c != '\u{a0}' && *c != '\u{202f}')
            .collect();
        let tail = tail.trim_end_matches(|c: char| !c.is_ascii_digit());
        Some(tail.to_string())
    }

    /// `amount` in `currency` with the currency's own decimals.
    fn currency(&self, amount: f64, currency: &str) -> String {
        let code = currency.trim().to_uppercase();
        let formatter = self
            .currencies
            .borrow_mut()
            .entry(code.clone())
            .or_insert_with(|| {
                let currency_type = CurrencyType::try_from_str(&code).ok()?;
                // The currency's symbol in this language, else its ISO code: English
                // has no symbol for UAH, and "UAH 1,234.50" beats a bare number.
                CurrencyFormatter::try_new_symbol(
                    (&self.locale).into(),
                    currency_type,
                    CurrencyFormatterOptions::default(),
                )
                .or_else(|_| {
                    CurrencyFormatter::try_new_code(
                        (&self.locale).into(),
                        currency_type,
                        CurrencyFormatterOptions::default(),
                    )
                })
                .ok()
                .map(std::rc::Rc::new)
            })
            .clone();
        // The amount goes in exactly as it is: the formatter rounds it to the
        // currency's own decimals from CLDR (none for JPY, three for BHD).
        let exact = Decimal::try_from_f64(amount, fixed_decimal::FloatPrecision::RoundTrip).ok();
        let (Some(formatter), Some(decimal)) = (formatter, exact) else {
            return format!("{amount} {code}");
        };
        formatter.format_fixed_decimal(&decimal).write_to_string().into_owned()
    }

    /// A date, in the language's medium style ("Jan 5, 2026", "5 січ. 2026 р."). Falls back to
    /// the ISO text when the language has no formatter.
    pub fn date(&self, date: civil::Date) -> String {
        let formatter = self
            .date
            .get_or_init(|| DateTimeFormatter::try_new((&self.locale).into(), YMD::medium()).ok());
        match (formatter, icu_date(date)) {
            (Some(formatter), Some(icu)) => formatter.format(&icu).write_to_string().into_owned(),
            _ => date.to_string(),
        }
    }

    /// A date and time to the minute, or to the second when `seconds`, in the language's medium
    /// style ("Jul 10, 2026, 1:30 PM").
    pub fn date_time(&self, value: civil::DateTime, seconds: bool) -> String {
        let formatter = self.date_time[usize::from(seconds)].get_or_init(|| {
            let fields = if seconds {
                YMD::medium().with_time_hms()
            } else {
                YMD::medium().with_time_hm()
            };
            DateTimeFormatter::try_new((&self.locale).into(), fields).ok()
        });
        match (formatter, icu_date(value.date()), icu_time(value.time())) {
            (Some(formatter), Some(date), Some(time)) => formatter
                .format(&IcuDateTime { date, time })
                .write_to_string()
                .into_owned(),
            _ => value.to_string(),
        }
    }

    /// A time of day to the minute, or to the second when `seconds`.
    pub fn time(&self, value: civil::Time, seconds: bool) -> String {
        let formatter = self.time[usize::from(seconds)].get_or_init(|| {
            let fields = if seconds { T::hms() } else { T::hm() };
            DateTimeFormatter::try_new((&self.locale).into(), fields).ok()
        });
        match (formatter, icu_time(value)) {
            (Some(formatter), Some(time)) => formatter.format(&time).write_to_string().into_owned(),
            _ => value.to_string(),
        }
    }

    /// How long ago (or how far ahead) `moment` is from `now`: "3 hours ago",
    /// "in 2 days", in the largest unit that fits; "now" within the same second.
    pub fn since(&self, moment: Timestamp, now: Timestamp) -> String {
        let seconds = moment.as_second() - now.as_second();
        let (unit, amount) = pick_unit(seconds);
        let mut options = RelativeTimeFormatterOptions::default();
        if amount == 0 {
            // The language's word for it, not "in 0 seconds".
            options = options.with_numeric(Numeric::Auto);
        }
        let prefs = (&self.locale).into();
        let formatter = match unit {
            Unit::Second => RelativeTimeFormatter::try_new_long_second(prefs, options),
            Unit::Minute => RelativeTimeFormatter::try_new_long_minute(prefs, options),
            Unit::Hour => RelativeTimeFormatter::try_new_long_hour(prefs, options),
            Unit::Day => RelativeTimeFormatter::try_new_long_day(prefs, options),
            Unit::Month => RelativeTimeFormatter::try_new_long_month(prefs, options),
            Unit::Year => RelativeTimeFormatter::try_new_long_year(prefs, options),
        };
        formatter.map_or_else(
            |_| moment.to_string(),
            |formatter| formatter.format(Decimal::from(amount)).write_to_string().into_owned(),
        )
    }
}

/// The largest unit in which `seconds` is at least one whole unit, and the signed
/// whole number of those units.
const fn pick_unit(seconds: i64) -> (Unit, i64) {
    const MINUTE: i64 = 60;
    const HOUR: i64 = 60 * MINUTE;
    const DAY: i64 = 24 * HOUR;
    const MONTH: i64 = 30 * DAY;
    const YEAR: i64 = 365 * DAY;
    let size = seconds.abs();
    let (unit, length) = if size < MINUTE {
        (Unit::Second, 1)
    } else if size < HOUR {
        (Unit::Minute, MINUTE)
    } else if size < DAY {
        (Unit::Hour, HOUR)
    } else if size < MONTH {
        (Unit::Day, DAY)
    } else if size < YEAR {
        (Unit::Month, MONTH)
    } else {
        (Unit::Year, YEAR)
    };
    (unit, seconds / length)
}

/// `value` as a decimal with exactly `decimals` fraction digits.
fn to_decimal_between(value: f64, min: u8, max: u8) -> Option<Decimal> {
    let mut decimal = Decimal::try_from_f64(value, fixed_decimal::FloatPrecision::RoundTrip).ok()?;
    decimal.round(-i16::from(max.max(min)));
    decimal.absolute.trim_end();
    decimal.absolute.pad_end(-i16::from(min));
    Some(decimal)
}

fn icu_date(date: civil::Date) -> Option<Date<Iso>> {
    let month = u8::try_from(date.month()).ok()?;
    let day = u8::try_from(date.day()).ok()?;
    Date::try_new_iso(i32::from(date.year()), month, day).ok()
}

fn icu_time(time: civil::Time) -> Option<Time> {
    Time::try_new(
        u8::try_from(time.hour()).ok()?,
        u8::try_from(time.minute()).ok()?,
        u8::try_from(time.second()).ok()?,
        0,
    )
    .ok()
}

/// The day a week starts on in `lang`, as CLDR says for the language's likely region: Monday in
/// `uk`, Sunday in `en` (the United States) and `ja`. An unknown language starts on Monday, as
/// ISO 8601 does.
pub fn first_day(lang: &str) -> Weekday {
    let locale: Locale = Language::custom(lang).tag().parse().unwrap_or(Locale::UNKNOWN);
    let Ok(week) = WeekInformation::try_new((&locale).into()) else {
        return Weekday::Monday;
    };
    match week.first_weekday {
        IcuWeekday::Tuesday => Weekday::Tuesday,
        IcuWeekday::Wednesday => Weekday::Wednesday,
        IcuWeekday::Thursday => Weekday::Thursday,
        IcuWeekday::Friday => Weekday::Friday,
        IcuWeekday::Saturday => Weekday::Saturday,
        IcuWeekday::Sunday => Weekday::Sunday,
        _ => Weekday::Monday,
    }
}

#[cfg(test)]
mod tests {
    use super::Formats;
    use laravel::time::civil::date;
    use laravel::time::{Timestamp, ToSpan};

    /// Each built-in language starts the week on the day CLDR gives its likely region.
    #[test]
    fn the_week_starts_where_the_language_starts_it() {
        use laravel::time::Weekday::{Monday, Sunday};

        let expected = [
            ("en", Sunday),
            ("uk", Monday),
            ("de", Monday),
            ("es", Monday),
            ("fr", Monday),
            ("it", Monday),
            ("ja", Sunday),
            ("nl", Monday),
            ("pl", Monday),
            ("pt_BR", Sunday),
            ("tr", Monday),
            ("zh_CN", Monday),
        ];
        for (lang, day) in expected {
            assert_eq!(super::first_day(lang), day, "{lang}");
        }
        // Every built-in language is in the list above.
        for language in crate::Language::built_in() {
            assert!(
                expected.iter().any(|(lang, _)| *lang == language.code()),
                "{}",
                language.code()
            );
        }
        // A region of its own wins over the language's.
        assert_eq!(super::first_day("en_GB"), Monday);
        assert_eq!(super::first_day("xx"), Monday);
    }

    #[test]
    fn numbers_follow_the_language() {
        assert_eq!(Formats::new("en").number(1_234.5, 2), "1,234.50");
        let uk = Formats::new("uk").number(1_234.5, 2);
        assert!(uk.ends_with("234,50"), "{uk}");
        assert_eq!(Formats::new("en").number(2.675, 0), "3");
        assert_eq!(Formats::new("en").number(-1_000_000.0, 0), "-1,000,000");
    }

    #[test]
    fn money_uses_the_currency_and_the_language() {
        assert_eq!(Formats::new("en").money(12_345.6, "usd"), "$12,345.60");
        let en = Formats::new("en");
        assert_eq!(
            en.money_with_decimals(12_345.6, "USD", Some(0)),
            "$12,346",
            "whole amounts"
        );
        assert_eq!(
            en.money_with_decimals(1.5, "JPY", Some(2)),
            "¥1.50",
            "more than the currency's own"
        );
        assert_eq!(en.money_with_decimals(-1_234.6, "USD", Some(0)), "-$1,235");
        assert_eq!(en.money_with_decimals(1_234.5, "USD", None), "$1,234.50");
        let uk = Formats::new("uk");
        assert_eq!(
            uk.money_with_decimals(1_234.6, "UAH", Some(0))
                .replace(['\u{a0}', '\u{202f}'], " "),
            uk.money(1_235.0, "UAH")
                .replace(['\u{a0}', '\u{202f}'], " ")
                .replace(",00", ""),
            "the language's own symbol and grouping, without decimals"
        );
        let uk = Formats::new("uk").money(12_345.6, "UAH");
        assert!(uk.contains("345,60") && uk.contains('₴'), "{uk}");
        assert!(Formats::new("en").money(1.0, "NOT A CODE").contains("NOT A CODE"));
    }

    #[test]
    fn numbers_drop_trailing_zeros_up_to_a_maximum() {
        let en = Formats::new("en");
        assert_eq!(en.number_between(1.5, 0, 2), "1.5");
        assert_eq!(en.number_between(1.256, 0, 2), "1.26");
        assert_eq!(en.number_between(1_234.0, 1, 3), "1,234.0");
    }

    #[test]
    fn currencies_say_their_digits_and_where_their_symbol_goes() {
        let en = Formats::new("en");
        let uk = Formats::new("uk");
        assert_eq!(en.currency_digits("USD"), 2);
        assert_eq!(en.currency_digits("JPY"), 0);
        assert_eq!(en.currency_digits("BHD"), 3);
        // A box to type money in says the currency's code, on the language's side.
        let de = Formats::new("de");
        assert_eq!(en.currency_affixes("USD"), ("USD".to_owned(), String::new()));
        assert_eq!(en.currency_affixes("UAH"), ("UAH".to_owned(), String::new()));
        assert_eq!(uk.currency_affixes("UAH"), (String::new(), "UAH".to_owned()));
        assert_eq!(uk.currency_affixes("USD"), (String::new(), "USD".to_owned()));
        assert_eq!(de.currency_affixes("EUR"), (String::new(), "EUR".to_owned()));
        assert_eq!(de.currency_affixes("USD"), (String::new(), "USD".to_owned()));
        assert_eq!(en.decimal_separator(), '.');
        assert_eq!(uk.decimal_separator(), ',');
    }

    #[test]
    fn money_uses_each_currency_s_own_decimals() {
        let en = Formats::new("en");
        assert_eq!(en.money(1_234.0, "JPY"), "¥1,234");
        assert_eq!(en.money(1_234.0, "KRW"), "₩1,234");
        assert_eq!(en.money(1.234, "BHD"), "BHD\u{a0}1.234");
        assert_eq!(en.money(1.5, "USD"), "$1.50");
        assert_eq!(
            en.money(1_234.5, "UAH").replace('\u{a0}', " "),
            "UAH 1,234.50",
            "a currency without a symbol in the language shows its code"
        );
    }

    #[test]
    fn dates_and_times_follow_the_language() {
        let day = date(2026, 1, 5);
        assert_eq!(Formats::new("en").date(day), "Jan 5, 2026");
        let uk = Formats::new("uk").date(day);
        assert!(uk.contains("2026") && uk.contains('5') && !uk.contains("Jan"), "{uk}");
        let moment = day.at(16, 9, 35, 0);
        let en = Formats::new("en");
        let minutes = en.date_time(moment, false);
        assert!(
            minutes.starts_with("Jan 5, 2026") && minutes.contains("4:09") && !minutes.contains("4:09:35"),
            "{minutes}"
        );
        assert!(en.date_time(moment, true).contains("4:09:35"));
        assert!(!en.time(moment.time(), false).contains(":35"));
        assert!(en.time(moment.time(), true).contains("4:09:35"));
        let uk = Formats::new("uk").date_time(moment, false);
        assert!(uk.contains("16:09") && !uk.contains("16:09:35"), "{uk}");
    }

    #[test]
    fn languages_with_a_region_format_as_that_region() {
        let day = date(2026, 1, 5);
        let pt = Formats::new("pt_BR");
        assert_eq!(pt.number(1_234.5, 2), "1.234,50");
        assert!(pt.date(day).contains("jan"), "{}", pt.date(day));
        let zh = Formats::new("zh_CN").date(day);
        assert!(zh.contains("2026年"), "{zh}");
        let de = Formats::new("de").number(1_234.5, 2);
        assert_eq!(de, "1.234,50");
        let ja = Formats::new("ja").money(1_234.0, "JPY");
        assert!(ja.contains("1,234") && !ja.contains('.'), "{ja}");
    }

    #[test]
    fn relative_times_pick_the_largest_unit() {
        let now: Timestamp = "2026-11-30T12:00:00Z".parse().unwrap();
        let en = Formats::new("en");
        assert_eq!(en.since(now - 3.hours(), now), "3 hours ago");
        assert_eq!(en.since(now - 10.seconds(), now), "10 seconds ago");
        assert_eq!(en.since(now, now), "now");
        assert_eq!(en.since(now - 24.hours(), now), "1 day ago");
        assert_eq!(en.since(now + 48.hours(), now), "in 2 days");
        assert_eq!(en.since(now - (400 * 24).hours(), now), "1 year ago");
        let uk = Formats::new("uk").since(now - 3.hours(), now);
        assert!(uk.contains('3') && uk.contains("тому"), "{uk}");
        assert_eq!(Formats::new("uk").since(now, now), "зараз");
    }
}

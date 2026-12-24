//! What a cell of a file says, written as the form's box for its field sends it. A spreadsheet
//! writes numbers and dates as its country does; which way isn't guessed where it can be read two
//! ways, but asked.

use laravel::time::Timestamp;
use laravel::time::civil::{Date, Time};
use serde::{Deserialize, Serialize};

/// What stands before the fraction of a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Decimal {
    Point,
    Comma,
}

/// Which number of `03/04/2026` is the day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum DateOrder {
    Day,
    Month,
}

/// What the values of a file say of how they are written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Guess<T> {
    /// No value of them can be read two ways.
    Unneeded,
    Known(T),
    /// They fit both ways, or some fit one and some the other.
    Unclear,
}

impl<T: Copy + PartialEq> Guess<T> {
    fn and(self, other: Self) -> Self {
        match (self, other) {
            (Self::Unneeded, guess) | (guess, Self::Unneeded) => guess,
            (Self::Known(one), Self::Known(two)) if one != two => Self::Unclear,
            // One clear value tells how the unclear ones are written.
            (Self::Known(known), _) | (_, Self::Known(known)) => Self::Known(known),
            (Self::Unclear, Self::Unclear) => Self::Unclear,
        }
    }
}

/// Puts together what each value says. Values that clearly go both ways stay unclear, whatever
/// comes after them.
fn together<T: Copy + PartialEq>(guesses: impl Iterator<Item = Guess<T>>) -> Guess<T> {
    let mut told = Guess::Unneeded;
    let mut known = None;
    for guess in guesses {
        if let Guess::Known(way) = guess {
            if known.is_some_and(|known| known != way) {
                return Guess::Unclear;
            }
            known = Some(way);
        }
        told = told.and(guess);
    }
    told
}

/// The decimal mark of `cells`, each with whether its field takes whole numbers only, where
/// `1,234` has no fraction.
pub(crate) fn guess_decimal<'a>(cells: impl Iterator<Item = (&'a str, bool)>) -> Guess<Decimal> {
    together(cells.map(|(cell, whole)| {
        let marks: Vec<(usize, char)> = cell.char_indices().filter(|(_, c)| matches!(c, '.' | ',')).collect();
        let Some(&(at, last)) = marks.last() else {
            return Guess::Unneeded;
        };
        let (this, other) = match last {
            '.' => (Decimal::Point, Decimal::Comma),
            _ => (Decimal::Comma, Decimal::Point),
        };
        if marks.iter().any(|(_, mark)| *mark != last) {
            return Guess::Known(this);
        }
        if marks.len() > 1 {
            return Guess::Known(other);
        }
        let before = cell[..at].chars().filter(char::is_ascii_digit).collect::<String>();
        let after = cell[at + 1..].chars().filter(char::is_ascii_digit).count();
        if after != 3 || before.is_empty() || before.starts_with('0') || before.len() > 3 {
            Guess::Known(this)
        } else if whole {
            Guess::Known(other)
        } else {
            Guess::Unclear
        }
    }))
}

pub(crate) fn guess_order<'a>(cells: impl Iterator<Item = &'a str>) -> Guess<DateOrder> {
    together(cells.map(|cell| {
        let (date, _) = date_and_time(cell);
        match numbers(date) {
            Some((mark, [first, second, _])) if first.len() <= 2 => {
                let above_twelve = |text: &str| text.parse::<u8>().is_ok_and(|number| number > 12);
                match (above_twelve(first), above_twelve(second)) {
                    (true, _) => Guess::Known(DateOrder::Day),
                    (_, true) => Guess::Known(DateOrder::Month),
                    // Nobody writes the month first with points.
                    _ if mark == '.' => Guess::Known(DateOrder::Day),
                    _ => Guess::Unclear,
                }
            }
            _ => Guess::Unneeded,
        }
    }))
}

/// `1 234,50` as `1234.50`; `None` for what is no number written that way. `currency` may stand
/// beside it.
pub(crate) fn number(cell: &str, decimal: Option<Decimal>, currency: Option<&str>) -> Option<String> {
    let bare = match currency {
        Some(code) => cell.replace(code, ""),
        None => cell.to_owned(),
    };
    let bare: String = bare
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '\'' | '’' | '$' | '€' | '£' | '¥' | '₴' | '₺'))
        .map(|c| if c == '−' { '-' } else { c })
        .collect();
    let (sign, digits) = match bare.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", bare.as_str()),
    };
    let (point, group) = match decimal {
        Some(Decimal::Comma) => (',', '.'),
        _ => ('.', ','),
    };
    let (whole, fraction) = digits.split_once(point).unwrap_or((digits, ""));
    let mut groups = whole.split(group);
    let first = groups.next().unwrap_or_default();
    let mut rest = groups.peekable();
    let grouped = rest.peek().is_none() || (matches!(first.len(), 1..=3) && rest.all(|part| part.len() == 3));
    let whole = whole.replace(group, "");
    let only_digits = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
    if !grouped || !only_digits(&whole) || !only_digits(fraction) || (whole.is_empty() && fraction.is_empty()) {
        return None;
    }
    let whole = if whole.is_empty() { "0" } else { &whole };
    // A spreadsheet writes 5 as 5.00 too.
    let fraction = fraction.trim_end_matches('0');
    Some(match fraction {
        "" => format!("{sign}{whole}"),
        fraction => format!("{sign}{whole}.{fraction}"),
    })
}

/// A cell with a date as `2026-12-24`. A time of midnight, which spreadsheets add, is left out.
pub(crate) fn date(cell: &str, order: Option<DateOrder>) -> Option<String> {
    let (date, time) = date_and_time(cell);
    if !time.is_empty() && read_time(time)? != Time::midnight() {
        return None;
    }
    Some(read_date(date, order)?.to_string())
}

/// A cell with a date and a time as `2026-12-24T10:30:00`; one that names its zone as it is.
pub(crate) fn moment(cell: &str, order: Option<DateOrder>) -> Option<String> {
    if cell.parse::<Timestamp>().is_ok() {
        return Some(cell.to_owned());
    }
    let (date, time) = date_and_time(cell);
    let time = if time.is_empty() {
        Time::midnight()
    } else {
        read_time(time)?
    };
    Some(read_date(date, order)?.to_datetime(time).to_string())
}

/// `9:30`, `09:30:15` or `2:30 PM` as `14:30:00`.
pub(crate) fn time(cell: &str) -> Option<String> {
    Some(read_time(cell)?.to_string())
}

/// What an export writes, what people do, and `words`, yes and no in the user's language.
pub(crate) fn yes_or_no(cell: &str, words: (&str, &str)) -> Option<bool> {
    let cell = cell.to_lowercase();
    if matches!(cell.as_str(), "1" | "true" | "yes" | "y" | "x" | "+") || cell == words.0.to_lowercase() {
        return Some(true);
    }
    let no = matches!(cell.as_str(), "" | "0" | "false" | "no" | "n" | "-") || cell == words.1.to_lowercase();
    no.then_some(false)
}

/// Text without the `'` an export puts before what a spreadsheet would run as a formula.
pub(crate) fn text(cell: &str) -> &str {
    match cell.strip_prefix('\'') {
        Some(rest) if rest.starts_with(['=', '+', '-', '@']) => rest,
        _ => cell,
    }
}

fn date_and_time(cell: &str) -> (&str, &str) {
    let cell = cell.trim();
    match cell.find([' ', 'T', '\u{a0}']) {
        Some(at) => (
            cell[..at].trim_end_matches(','),
            cell[at..].trim_start_matches(['T', ' ', '\u{a0}']),
        ),
        None => (cell, ""),
    }
}

/// The three numbers of a date, and the mark between them.
fn numbers(date: &str) -> Option<(char, [&str; 3])> {
    let mark = date.chars().find(|c| matches!(c, '.' | '/' | '-'))?;
    let mut parts = date.trim_end_matches('.').split(mark);
    let three = [parts.next()?, parts.next()?, parts.next()?];
    let digits = |part: &&str| matches!(part.len(), 1..=4) && part.bytes().all(|byte| byte.is_ascii_digit());
    (parts.next().is_none() && three.iter().all(digits)).then_some((mark, three))
}

fn read_date(date: &str, order: Option<DateOrder>) -> Option<Date> {
    let (_, [first, second, third]) = numbers(date)?;
    if first.len() == 4 {
        return Date::new(first.parse().ok()?, second.parse().ok()?, third.parse().ok()?).ok();
    }
    let (day, month) = match order? {
        DateOrder::Day => (first, second),
        DateOrder::Month => (second, first),
    };
    let year = match (third.len(), third.parse::<i16>().ok()?) {
        (4, year) => year,
        // As spreadsheets read two digits.
        (2, year) if year < 70 => 2000 + year,
        (2, year) => 1900 + year,
        _ => return None,
    };
    Date::new(year, month.parse().ok()?, day.parse().ok()?).ok()
}

fn read_time(time: &str) -> Option<Time> {
    let lower = time.trim().to_ascii_lowercase();
    let (clock, afternoon) = match (lower.strip_suffix("am"), lower.strip_suffix("pm")) {
        (Some(clock), _) => (clock.trim(), Some(false)),
        (_, Some(clock)) => (clock.trim(), Some(true)),
        _ => (lower.as_str(), None),
    };
    let mut parts = clock.split(':');
    let hour: i8 = parts.next()?.parse().ok()?;
    let minute: i8 = parts.next()?.parse().ok()?;
    let second: i8 = match parts.next() {
        // A fraction of a second isn't kept.
        Some(second) => second.split('.').next()?.parse().ok()?,
        None => 0,
    };
    let hour = match afternoon {
        None => hour,
        Some(_) if !(1..=12).contains(&hour) => return None,
        Some(afternoon) => hour % 12 + if afternoon { 12 } else { 0 },
    };
    if parts.next().is_some() {
        return None;
    }
    Time::new(hour, minute, second, 0).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decimal(cells: &[&str]) -> Guess<Decimal> {
        guess_decimal(cells.iter().map(|cell| (*cell, false)))
    }

    #[test]
    fn the_decimal_mark_is_told_by_the_values_or_asked() {
        assert_eq!(decimal(&["12", "7"]), Guess::Unneeded);
        assert_eq!(decimal(&["45,50", "1,234"]), Guess::Known(Decimal::Comma));
        assert_eq!(decimal(&["1,234.50"]), Guess::Known(Decimal::Point));
        assert_eq!(decimal(&["1.234.567"]), Guess::Known(Decimal::Comma));
        assert_eq!(decimal(&["0.125"]), Guess::Known(Decimal::Point));
        assert_eq!(decimal(&["1,234", "12"]), Guess::Unclear);
        assert_eq!(decimal(&["1,5", "1.5", "2,5"]), Guess::Unclear);
        assert_eq!(
            guess_decimal([("1,234", true)].into_iter()),
            Guess::Known(Decimal::Point)
        );
    }

    #[test]
    fn numbers_are_read_as_the_file_writes_them() {
        let comma = Some(Decimal::Comma);
        let point = Some(Decimal::Point);
        assert_eq!(number("1 234,50", comma, None).as_deref(), Some("1234.5"));
        assert_eq!(number("1.234,56 ₴", comma, None).as_deref(), Some("1234.56"));
        assert_eq!(number("USD -1,234.56", point, Some("USD")).as_deref(), Some("-1234.56"));
        assert_eq!(number("5,00", comma, None).as_deref(), Some("5"));
        assert_eq!(number("12", None, None).as_deref(), Some("12"));
        // Not what the mark that was said makes of it: 1.23 isn't 123.
        assert_eq!(number("1.23", comma, None), None);
        assert_eq!(number("ten", point, None), None);
        assert_eq!(number("12kg", point, None), None);
        assert_eq!(number("", point, None), None);
        assert_eq!(number("-", point, None), None);
    }

    #[test]
    fn the_order_of_a_date_is_told_by_the_values_or_asked() {
        let order = |cells: &[&str]| guess_order(cells.iter().copied());
        assert_eq!(order(&["2026-12-24", ""]), Guess::Unneeded);
        assert_eq!(order(&["03/04/2026", "24/12/2026"]), Guess::Known(DateOrder::Day));
        assert_eq!(order(&["12/24/26 10:30 AM"]), Guess::Known(DateOrder::Month));
        assert_eq!(order(&["03.04.2026"]), Guess::Known(DateOrder::Day));
        assert_eq!(order(&["03/04/2026"]), Guess::Unclear);
        assert_eq!(order(&["24/12/2026", "12/24/2026", "24/12/2026"]), Guess::Unclear);
    }

    #[test]
    fn dates_and_times_are_written_as_a_form_sends_them() {
        let day = Some(DateOrder::Day);
        let month = Some(DateOrder::Month);
        assert_eq!(date("2026-12-24", None).as_deref(), Some("2026-12-24"));
        assert_eq!(date("3.4.2026", day).as_deref(), Some("2026-04-03"));
        assert_eq!(date("3/4/26", month).as_deref(), Some("2026-03-04"));
        assert_eq!(date("24.12.2026 0:00:00", day).as_deref(), Some("2026-12-24"));
        assert_eq!(date("24.12.2026 9:30", day), None);
        assert_eq!(date("31.02.2026", day), None);
        assert_eq!(date("03/04/2026", None), None);
        assert_eq!(date("soon", day), None);
        assert_eq!(moment("24.12.2026 9:30", day).as_deref(), Some("2026-12-24T09:30:00"));
        assert_eq!(
            moment("12/24/2026 2:30 PM", month).as_deref(),
            Some("2026-12-24T14:30:00")
        );
        assert_eq!(
            moment("2026-12-24T08:30:00Z", None).as_deref(),
            Some("2026-12-24T08:30:00Z")
        );
        assert_eq!(time("12:05 am").as_deref(), Some("00:05:00"));
        assert_eq!(time("25:00"), None);
    }

    #[test]
    fn yes_no_and_formulas() {
        let words = ("Так", "Ні");
        assert_eq!(yes_or_no("ТАК", words), Some(true));
        assert_eq!(yes_or_no("false", words), Some(false));
        assert_eq!(yes_or_no("", words), Some(false));
        assert_eq!(yes_or_no("maybe", words), None);
        assert_eq!(text("'=1+1"), "=1+1");
        assert_eq!(text("'tis"), "'tis");
    }
}

//! Finds out how a CSV file is written, from its first rows: the separator, if there are names on top, and which columns are
//! numbers or dates.

use memchr::{memchr, memchr2};

use crate::csv::sample_rows;
use crate::source::{Cell, Kind};

const SEPARATORS: [u8; 4] = *b",;\t|";
/// What programs write for a number that they don't have.
pub const NOTHING: [&str; 7] = ["NA", "N/A", "NULL", "null", "\\N", "NaN", "nan"];

/// The one that cuts the most rows into equally many cells, and into many of them.
pub fn find_separator(text: &[u8], is_whole: bool) -> u8 {
    let score = |separator: u8| {
        let rows = sample_rows(text, separator, 50, is_whole);
        let width = rows.first().map_or(0, |(row, _)| row.len());
        let same = rows.iter().filter(|(row, _)| row.len() == width).count();
        if width > 1 { (same * 100 / rows.len(), width) } else { (0, 0) }
    };
    // The first one of several that are equally good.
    SEPARATORS.into_iter().rev().max_by_key(|separator| score(*separator)).unwrap_or(b',')
}

/// True when the first row has the names of the columns: it is all words, or it has a word above numbers.
pub fn is_names(rows: &[(Vec<String>, usize)]) -> bool {
    let Some(((first, _), others)) = rows.split_first() else { return false };
    let is_word = |cell: &str| !cell.is_empty() && number(cell, true).is_none() && !is_date(cell);
    let is_above_numbers = |column: usize| {
        let below = others.iter().filter_map(|(row, _)| row.get(column));
        kind_of(below, true) == Kind::Number
    };
    first.iter().all(|cell| cell.is_empty() || is_word(cell))
        || first.iter().enumerate().any(|(column, cell)| {
            is_word(cell) && !NOTHING.contains(&cell.as_str()) && is_above_numbers(column)
        })
}

/// A number as people and programs write it. `007` and `+34 600` are not numbers, because they would lose something.
pub fn number(text: &str, decimal_comma: bool) -> Option<Cell<'static>> {
    let text = text.trim();
    let digits = text.strip_prefix('-').unwrap_or(text).as_bytes();
    if !digits.first()?.is_ascii_digit() {
        return None;
    }
    if digits[0] == b'0' && digits.get(1).is_some_and(u8::is_ascii_digit) {
        return None;
    }
    if decimal_comma && memchr2(b',', b'.', digits).is_some() {
        let (whole, part) = text.split_once(',').unwrap_or((text, "0"));
        let groups_fit = whole.split('.').skip(1).all(|group| group.len() == 3);
        if !groups_fit || part.contains('.') {
            return None;
        }
        return format!("{}.{part}", whole.replace('.', "")).parse().ok().map(Cell::Real);
    }
    if let Ok(whole) = text.parse() {
        return Some(Cell::Whole(whole));
    }
    let is_plain = digits.iter().all(|byte| byte.is_ascii_digit() || b".eE+-".contains(byte));
    // A number with more digits than a computer keeps is a name, such as that of an account.
    let is_exact = memchr(b'.', digits).is_some() || digits.len() < 18;
    if is_plain && is_exact { text.parse().ok().map(Cell::Real) } else { None }
}

pub fn has_decimal_commas<'a>(values: impl Iterator<Item = &'a String>) -> bool {
    let mut has_comma = false;
    for value in values.filter(|value| !value.is_empty() && !NOTHING.contains(&value.as_str())) {
        if number(value, true).is_none() {
            return false;
        }
        has_comma |= value.contains(',');
    }
    has_comma
}

pub fn kind_of<'a>(values: impl Iterator<Item = &'a String>, decimal_comma: bool) -> Kind {
    let mut kinds = values
        .filter(|value| !value.is_empty() && !NOTHING.contains(&value.as_str()))
        .map(|value| match number(value, decimal_comma) {
            Some(_) => Kind::Number,
            None if is_date(value) => Kind::Date,
            None => Kind::Text,
        });
    let Some(first) = kinds.next() else { return Kind::Text };
    if kinds.all(|kind| kind == first) { first } else { Kind::Text }
}

/// `2026-12-27`, also with a time after it. These are in order when they are sorted as text.
fn is_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    let is_day = |bytes: &[u8]| {
        bytes.iter().enumerate().all(|(at, byte)| match at {
            4 | 7 => *byte == b'-',
            _ => byte.is_ascii_digit(),
        })
    };
    bytes.len() >= 10 && is_day(&bytes[..10]) && matches!(bytes.get(10), None | Some(b' ' | b'T'))
}

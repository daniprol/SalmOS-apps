//! Reads a CSV file row by row, also one that is larger than the memory.

use std::borrow::Cow;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::ops::Range;

use memchr::{memchr, memchr2};

use crate::guess::{NOTHING, find_separator, has_decimal_commas, is_names, kind_of, number};
use crate::source::{Cell, Column, Kind, clean_name};

/// How much of a file is read to find out how it is written.
const SAMPLE: u64 = 256 * 1024;
const BUFFER: usize = 256 * 1024;
/// A longer row means that a quote was opened and never closed.
const LONGEST_ROW: usize = 4 * 1024 * 1024;

/// How a CSV file is written.
#[derive(Debug, Clone, PartialEq)]
pub struct Csv {
    pub path: String,
    separator: u8,
    /// Where the first row with data starts.
    start: u64,
    /// `1.234,5` and not `1234.5`, as in many countries of Europe.
    decimal_comma: bool,
    pub columns: Vec<Column>,
}

impl Csv {
    pub fn open(path: &str) -> Result<Csv, String> {
        let mut file = File::open(path).map_err(|error| error.to_string())?;
        let mut sample = Vec::new();
        file.by_ref().take(SAMPLE).read_to_end(&mut sample).map_err(|error| error.to_string())?;
        let is_whole = (sample.len() as u64) < SAMPLE;
        if sample.starts_with(&[0xff, 0xfe]) || sample.starts_with(&[0xfe, 0xff]) {
            return Err("this text is UTF-16. Save it as UTF-8 first".into());
        }
        if memchr(0, &sample).is_some() {
            return Err("this is not a text".into());
        }
        let mark = if sample.starts_with(b"\xef\xbb\xbf") { 3 } else { 0 };
        let text = &sample[mark..];
        let separator = find_separator(text, is_whole);
        let mut rows = sample_rows(text, separator, usize::MAX, is_whole);
        let Some(end) = rows.first().map(|(_, end)| *end) else {
            return Err("there is nothing in this file".into());
        };
        let has_names = is_names(&rows);
        let start = mark + if has_names { end } else { 0 };
        let mut names = if has_names { rows.remove(0).0 } else { Vec::new() };
        let widest = rows.iter().map(|(row, _)| row.len()).max().unwrap_or(0);
        names.resize(names.len().max(widest), String::new());
        let rows: Vec<Vec<String>> = rows.into_iter().map(|(row, _)| row).collect();

        let values = |column: usize| rows.iter().filter_map(move |row| row.get(column));
        let decimal_comma =
            separator != b',' && (0..names.len()).any(|column| has_decimal_commas(values(column)));
        let mut columns: Vec<Column> = Vec::new();
        for (index, name) in names.iter().enumerate() {
            let name = clean_name(name, index, &columns);
            columns.push(Column { name, kind: kind_of(values(index), decimal_comma) });
        }
        Ok(Csv { path: path.into(), separator, start: start as u64, decimal_comma, columns })
    }

    /// All rows from the start. Only the first `wanted` columns can be asked for.
    pub fn rows(&self, wanted: usize) -> Result<CsvRows, String> {
        let mut file = File::open(&self.path).map_err(|error| error.to_string())?;
        file.seek(SeekFrom::Start(self.start)).map_err(|error| error.to_string())?;
        Ok(CsvRows {
            file,
            buffer: vec![0; BUFFER],
            filled: 0,
            row: 0..0,
            is_last: false,
            separator: self.separator,
            decimal_comma: self.decimal_comma,
            is_number: self.columns.iter().map(|column| column.kind == Kind::Number).collect(),
            wanted,
            fields: Vec::new(),
        })
    }
}

/// Goes through the rows of a file.
pub struct CsvRows {
    file: File,
    buffer: Vec<u8>,
    /// How much of the buffer is from the file.
    filled: usize,
    /// Where the row is in the buffer.
    row: Range<usize>,
    /// The end of the file is in the buffer.
    is_last: bool,
    separator: u8,
    decimal_comma: bool,
    is_number: Vec<bool>,
    wanted: usize,
    fields: Vec<Field>,
}

impl CsvRows {
    /// Goes to the next row. False after the last one.
    pub fn next(&mut self) -> Result<bool, String> {
        loop {
            let rest = &self.buffer[self.row.end..self.filled];
            let end = row_end(rest, self.separator, self.wanted, self.is_last, &mut self.fields);
            if let Some(end) = end {
                self.row = self.row.end..self.row.end + end;
                if is_blank(&self.buffer[self.row.clone()]) {
                    continue;
                }
                return Ok(true);
            }
            if self.is_last {
                return Ok(false);
            }
            self.read_more()?;
        }
    }

    /// Keeps the row that has only begun, and fills the rest of the buffer.
    fn read_more(&mut self) -> Result<(), String> {
        self.buffer.copy_within(self.row.end..self.filled, 0);
        self.filled -= self.row.end;
        self.row = 0..0;
        if self.filled == self.buffer.len() {
            if self.filled >= LONGEST_ROW {
                return Err("a row is longer than 4 MB. Is a quote not closed?".into());
            }
            self.buffer.resize(self.filled * 2, 0);
        }
        let read = self.file.read(&mut self.buffer[self.filled..]);
        let count = read.map_err(|error| error.to_string())?;
        self.filled += count;
        self.is_last = count == 0;
        Ok(())
    }

    pub fn cell(&self, column: usize) -> Cell<'_> {
        let Some(field) = self.fields.get(column) else { return Cell::Nothing };
        let text = field.text(&self.buffer[self.row.clone()]);
        if text.is_empty() {
            return Cell::Nothing;
        }
        if self.is_number.get(column) == Some(&true) {
            if let Some(number) = number(&text, self.decimal_comma) {
                return number;
            }
            if NOTHING.contains(&&*text) {
                return Cell::Nothing;
            }
        }
        Cell::Text(text)
    }
}

/// Where one cell is in its row.
#[derive(Debug, Clone, PartialEq)]
struct Field {
    place: Range<usize>,
    is_quoted: bool,
}

impl Field {
    fn text<'a>(&self, row: &'a [u8]) -> Cow<'a, str> {
        let bytes = &row[self.place.clone()];
        if !self.is_quoted {
            return words(bytes);
        }
        let mut text = Vec::with_capacity(bytes.len());
        let mut rest = &bytes[1..];
        while let Some(quote) = memchr(b'"', rest) {
            text.extend_from_slice(&rest[..quote]);
            rest = &rest[quote + 1..];
            if rest.first() == Some(&b'"') {
                text.push(b'"');
                rest = &rest[1..];
            }
        }
        text.extend_from_slice(rest);
        Cow::Owned(words(&text).into_owned())
    }
}

/// What is not UTF-8 is most likely from an old Windows, where each byte is a letter.
fn words(bytes: &[u8]) -> Cow<'_, str> {
    match std::str::from_utf8(bytes) {
        Ok(text) => Cow::Borrowed(text),
        Err(_) => Cow::Owned(bytes.iter().map(|byte| char::from(*byte)).collect()),
    }
}

/// The length of the row at the start of `text`, with the end of its line. It puts the first `wanted` cells into `fields`. None when
/// the end of the row isn't there yet, or no row at all.
fn row_end(
    text: &[u8],
    separator: u8,
    wanted: usize,
    is_last: bool,
    fields: &mut Vec<Field>,
) -> Option<usize> {
    fields.clear();
    if text.is_empty() {
        return None;
    }
    let mut at = 0;
    while fields.len() < wanted {
        let start = at;
        let is_quoted = text.get(at) == Some(&b'"');
        if is_quoted {
            at = after_quotes(text, at, is_last)?;
        }
        let end = match memchr2(separator, b'\n', &text[at..]) {
            Some(length) => at + length,
            None if is_last => text.len(),
            None => return None,
        };
        let is_end = text.get(end) != Some(&separator);
        let cut = usize::from(is_end && end > start && text[end - 1] == b'\r');
        fields.push(Field { place: start..end - cut, is_quoted });
        if is_end {
            return Some((end + 1).min(text.len()));
        }
        at = end + 1;
    }
    // Only the end of the line matters now. A quote opens a cell when it is the first letter of it.
    loop {
        match memchr2(b'"', b'\n', &text[at..]) {
            Some(length) if text[at + length] == b'\n' => return Some(at + length + 1),
            Some(length) => {
                let quote = at + length;
                let is_opening = quote == 0 || text[quote - 1] == separator;
                at = if is_opening { after_quotes(text, quote, is_last)? } else { quote + 1 };
            }
            None if is_last => return Some(text.len()),
            None => return None,
        }
    }
}

/// The place after the quote that closes the one at `start`.
fn after_quotes(text: &[u8], start: usize, is_last: bool) -> Option<usize> {
    let mut at = start + 1;
    while let Some(length) = memchr(b'"', &text[at..]) {
        at += length + 1;
        match text.get(at) {
            Some(b'"') => at += 1,
            None if !is_last => return None,
            _ => return Some(at),
        }
    }
    is_last.then_some(text.len())
}

fn is_blank(row: &[u8]) -> bool {
    row.iter().all(|byte| matches!(byte, b'\r' | b'\n'))
}

/// The rows of a text, each with the place after it.
pub fn sample_rows(
    text: &[u8],
    separator: u8,
    most: usize,
    is_whole: bool,
) -> Vec<(Vec<String>, usize)> {
    let (mut rows, mut fields, mut at) = (Vec::new(), Vec::new(), 0);
    while rows.len() < most
        && let Some(length) = row_end(&text[at..], separator, usize::MAX, is_whole, &mut fields)
    {
        let row = &text[at..at + length];
        at += length;
        if !is_blank(row) {
            let cells = fields.iter().map(|field| field.text(row).into_owned()).collect();
            rows.push((cells, at));
        }
    }
    rows
}

#[cfg(test)]
#[path = "csv_tests.rs"]
mod tests;

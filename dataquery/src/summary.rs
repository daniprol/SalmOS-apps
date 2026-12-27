//! What is in one column: how many different values, the first and the last of them, and the most frequent ones.

use std::cmp::Ordering;
use std::collections::HashMap;

use rusqlite::types::ValueRef;
use serde::{Deserialize, Serialize};

use crate::question::{number, shown};

const TOP_VALUES: usize = 10;
/// More different values would need too much memory.
const MOST_VALUES: usize = 1_000_000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    pub table: String,
    pub column: String,
    pub rows: usize,
    pub empty: usize,
    pub different: usize,
    /// There are more different values than were counted, so nobody knows the most frequent ones.
    pub has_more: bool,
    pub least: String,
    pub most: String,
    /// Only for numbers.
    pub average: String,
    /// The most frequent values, each with how often it is there.
    pub top: Vec<(String, usize)>,
}

/// Takes the values one by one.
#[derive(Default)]
pub struct Counter {
    rows: usize,
    empty: usize,
    /// How often each value is there.
    times: HashMap<Vec<u8>, usize>,
    has_more: bool,
    /// The first and the last value.
    ends: Option<(Vec<u8>, Vec<u8>)>,
    sum: f64,
    numbers: usize,
    /// The value as bytes, to look it up without asking for new memory each time.
    key: Vec<u8>,
}

impl Counter {
    pub fn add(&mut self, value: ValueRef) {
        self.rows += 1;
        if matches!(value, ValueRef::Null | ValueRef::Text(b"")) {
            self.empty += 1;
            return;
        }
        match value {
            ValueRef::Integer(value) => self.add_number(value as f64),
            ValueRef::Real(value) => self.add_number(value),
            _ => {}
        }
        self.key.clear();
        match value {
            ValueRef::Null => {}
            ValueRef::Integer(value) => add_bytes(&mut self.key, b'i', &value.to_le_bytes()),
            ValueRef::Real(value) => add_bytes(&mut self.key, b'r', &value.to_le_bytes()),
            ValueRef::Text(text) => add_bytes(&mut self.key, b't', text),
            ValueRef::Blob(bytes) => add_bytes(&mut self.key, b'b', bytes),
        }
        match &mut self.ends {
            None => self.ends = Some((self.key.clone(), self.key.clone())),
            Some((least, most)) => {
                if compare(value, value_of(least)) == Ordering::Less {
                    least.clone_from(&self.key);
                } else if compare(value, value_of(most)) == Ordering::Greater {
                    most.clone_from(&self.key);
                }
            }
        }
        if let Some(times) = self.times.get_mut(&self.key) {
            *times += 1;
        } else if self.times.len() < MOST_VALUES {
            self.times.insert(self.key.clone(), 1);
        } else {
            self.has_more = true;
        }
    }

    fn add_number(&mut self, value: f64) {
        self.sum += value;
        self.numbers += 1;
    }

    pub fn summary(self, table: &str, column: &str) -> Summary {
        let mut top: Vec<_> = self.times.iter().collect();
        top.sort_unstable_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
        top.truncate(if self.has_more { 0 } else { TOP_VALUES });
        let is_all_numbers = self.numbers > 0 && self.numbers == self.rows - self.empty;
        let average = self.sum / self.numbers as f64;
        let ends = self.ends.as_ref();
        Summary {
            table: table.into(),
            column: column.into(),
            rows: self.rows,
            empty: self.empty,
            different: self.times.len(),
            has_more: self.has_more,
            least: ends.map(|(least, _)| shown(value_of(least))).unwrap_or_default(),
            most: ends.map(|(_, most)| shown(value_of(most))).unwrap_or_default(),
            average: if is_all_numbers { number(average) } else { String::new() },
            top: top.into_iter().map(|(key, times)| (shown(value_of(key)), *times)).collect(),
        }
    }
}

fn add_bytes(key: &mut Vec<u8>, kind: u8, bytes: &[u8]) {
    key.push(kind);
    key.extend_from_slice(bytes);
}

/// The value that a key was made from.
fn value_of(key: &[u8]) -> ValueRef<'_> {
    let Some((kind, bytes)) = key.split_first() else { return ValueRef::Null };
    match (kind, <[u8; 8]>::try_from(bytes)) {
        (b'i', Ok(bytes)) => ValueRef::Integer(i64::from_le_bytes(bytes)),
        (b'r', Ok(bytes)) => ValueRef::Real(f64::from_le_bytes(bytes)),
        (b't', _) => ValueRef::Text(bytes),
        _ => ValueRef::Blob(bytes),
    }
}

/// The order of SQLite: numbers, then texts, then other bytes.
fn compare(a: ValueRef, b: ValueRef) -> Ordering {
    let ((a_kind, a_number, a_bytes), (b_kind, b_number, b_bytes)) = (rank(a), rank(b));
    a_kind.cmp(&b_kind).then(a_number.total_cmp(&b_number)).then(a_bytes.cmp(b_bytes))
}

fn rank(value: ValueRef<'_>) -> (u8, f64, &[u8]) {
    match value {
        ValueRef::Null => (0, 0.0, &[]),
        ValueRef::Integer(value) => (1, value as f64, &[]),
        ValueRef::Real(value) => (1, value, &[]),
        ValueRef::Text(text) => (2, 0.0, text),
        ValueRef::Blob(bytes) => (3, 0.0, bytes),
    }
}

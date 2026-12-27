//! What a file looks like to SQLite: a table that it can go through row by row. This is the only place that knows
//! which kinds of files there are.

use std::borrow::Cow;
use std::ffi::{CStr, c_int};
use std::sync::Arc;

use rusqlite::types::Null;
use rusqlite::vtab::{
    Context, CreateVTab, Filters, IndexInfo, Module, VTab, VTabConnection, VTabCursor, VTabKind,
};
use rusqlite::{Connection, Error, ffi};
use serde::{Deserialize, Serialize};

use crate::csv::{Csv, CsvRows};
use crate::parquet_file::{Parquet, ParquetRows};

/// The name of a column is never longer than this.
const LONGEST_NAME: usize = 80;
/// The column with this place, and all after it, share the last sign in the mask of SQLite.
const LAST_IN_MASK: usize = 63;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Column {
    pub name: String,
    pub kind: Kind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Number,
    /// Written as `2026-12-27` or `2026-12-27 21:30:00`, so that it can be compared and sorted.
    Date,
    Text,
    /// Bytes that are no text, such as a picture.
    Data,
}

impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Kind::Number => "number",
            Kind::Date => "date",
            Kind::Text => "text",
            Kind::Data => "data",
        }
    }
}

/// One value.
#[derive(Debug, Clone, PartialEq)]
pub enum Cell<'a> {
    Nothing,
    Whole(i64),
    Real(f64),
    Text(Cow<'a, str>),
    Data(&'a [u8]),
}

/// A file with one table.
#[derive(Debug, Clone)]
pub enum Source {
    Csv(Csv),
    Parquet(Arc<Parquet>),
}

impl Source {
    pub fn columns(&self) -> &[Column] {
        match self {
            Source::Csv(csv) => &csv.columns,
            Source::Parquet(parquet) => &parquet.columns,
        }
    }

    /// `is_used` says which columns will be asked for, so that the others are not read.
    fn rows(&self, is_used: &dyn Fn(usize) -> bool) -> Result<Rows, String> {
        match self {
            Source::Csv(csv) => {
                let last = (0..csv.columns.len()).rev().find(|column| is_used(*column));
                Ok(Rows::Csv(csv.rows(last.map_or(0, |last| last + 1))?))
            }
            Source::Parquet(parquet) => Ok(Rows::Parquet(parquet.rows(is_used)?)),
        }
    }
}

/// A name without line breaks, that no other column has. SQLite doesn't see a difference between `a` and `A`.
pub fn clean_name(name: &str, index: usize, others: &[Column]) -> String {
    let words: Vec<&str> = name
        .split(|letter: char| letter.is_whitespace() || letter.is_control())
        .filter(|word| !word.is_empty())
        .collect();
    let mut name: String = words.join(" ").chars().take(LONGEST_NAME).collect();
    if name.is_empty() {
        name = format!("column_{}", index + 1);
    }
    let is_taken = |name: &str| others.iter().any(|it| it.name.eq_ignore_ascii_case(name));
    if !is_taken(&name) {
        return name;
    }
    (2..).map(|number| format!("{name}_{number}")).find(|name| !is_taken(name)).unwrap_or(name)
}

/// A name as it stands in SQL.
pub fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// Makes a table of each source. `names` has one for each of them.
pub fn add_tables(
    connection: &Connection,
    sources: Vec<Source>,
    names: &[String],
) -> rusqlite::Result<()> {
    const MODULE: Module<SourceTable> = Module::read_only_module();
    connection.create_module(c"file", &MODULE, Some(sources))?;
    for (index, name) in names.iter().enumerate() {
        connection
            .execute_batch(&format!("CREATE VIRTUAL TABLE {} USING file({index})", quoted(name)))?;
    }
    Ok(())
}

fn failed(problem: String) -> Error {
    Error::ModuleError(problem)
}

/// SQLite works with the first field of this struct and of the next one, so they have to look as in C.
#[repr(C)]
struct SourceTable {
    base: ffi::sqlite3_vtab,
    source: Source,
}

// SAFETY: the program has only one thread, and `base` is the first field.
unsafe impl Send for SourceTable {}

// SAFETY: `SourceTable` is `repr(C)`, and `base` is its first field.
unsafe impl VTab for SourceTable {
    type Aux = Vec<Source>;
    type Cursor<'a> = Cursor;

    fn connect(
        _: &mut VTabConnection,
        sources: Option<&Vec<Source>>,
        _: &str,
        _: &str,
        _: &str,
        args: &[&str],
    ) -> rusqlite::Result<(Cow<'static, CStr>, Self)> {
        let index = args.first().and_then(|index| index.parse::<usize>().ok());
        let source = index.and_then(|index| sources?.get(index)).cloned();
        let source = source.ok_or_else(|| failed("there is no such file".into()))?;
        let columns: Vec<_> = source.columns().iter().map(|column| quoted(&column.name)).collect();
        let schema = format!("CREATE TABLE file({})", columns.join(", "));
        let schema = std::ffi::CString::new(schema).map_err(|error| failed(error.to_string()))?;
        Ok((Cow::Owned(schema), SourceTable { base: ffi::sqlite3_vtab::default(), source }))
    }

    /// Every question goes through the whole file. Only the columns that it uses are read.
    fn best_index(&self, info: &mut IndexInfo) -> rusqlite::Result<bool> {
        info.set_estimated_cost(1_000_000.0);
        let used = info.col_used();
        info.set_idx_str(&used.to_string())?;
        Ok(true)
    }

    fn open(&self) -> rusqlite::Result<Cursor> {
        let source = self.source.clone();
        Ok(Cursor { base: ffi::sqlite3_vtab_cursor::default(), source, rows: None, row: 0 })
    }
}

impl CreateVTab for SourceTable {
    const KIND: VTabKind = VTabKind::Default;
}

enum Rows {
    Csv(CsvRows),
    Parquet(ParquetRows),
}

#[repr(C)]
struct Cursor {
    base: ffi::sqlite3_vtab_cursor,
    source: Source,
    /// None after the last row.
    rows: Option<Rows>,
    row: i64,
}

// SAFETY: `Cursor` is `repr(C)`, and `base` is its first field.
unsafe impl VTabCursor for Cursor {
    fn filter(&mut self, _: c_int, used: Option<&CStr>, _: &Filters<'_>) -> rusqlite::Result<()> {
        let used = used.and_then(|used| used.to_str().ok()?.parse().ok()).unwrap_or(u64::MAX);
        let is_used = |column: usize| used >> column.min(LAST_IN_MASK) & 1 == 1;
        self.rows = Some(self.source.rows(&is_used).map_err(failed)?);
        self.row = 0;
        self.next()
    }

    fn next(&mut self) -> rusqlite::Result<()> {
        let is_there = match &mut self.rows {
            Some(Rows::Csv(rows)) => rows.next(),
            Some(Rows::Parquet(rows)) => rows.next(),
            None => Ok(false),
        };
        self.row += 1;
        if !is_there.map_err(failed)? {
            self.rows = None;
        }
        Ok(())
    }

    fn eof(&self) -> bool {
        self.rows.is_none()
    }

    fn column(&self, context: &mut Context, column: c_int) -> rusqlite::Result<()> {
        let column = column as usize;
        let cell = match &self.rows {
            Some(Rows::Csv(rows)) => rows.cell(column),
            Some(Rows::Parquet(rows)) => rows.cell(column),
            None => Cell::Nothing,
        };
        match cell {
            Cell::Nothing => context.set_result(Null),
            Cell::Whole(number) => context.set_result(number),
            Cell::Real(number) => context.set_result(number),
            Cell::Text(text) => context.set_result(&*text),
            Cell::Data(bytes) => context.set_result(bytes),
        }
    }

    fn rowid(&self) -> rusqlite::Result<i64> {
        Ok(self.row)
    }
}

//! Answers questions in SQL: a page of rows, how many there are, all of them as a CSV text, or
//! what is in one column.

use rusqlite::types::ValueRef;
use rusqlite::{Connection, Error, Rows, Statement};
use serde::{Deserialize, Serialize};

use crate::source::quoted;
use crate::summary::{Counter, Summary};

/// How many rows a window has at a time.
pub const PAGE: usize = 200;
/// A question with more columns shows only the first of them.
const MOST_COLUMNS: usize = 100;
/// Longer cells are cut on the page. A question for one of them, or saving, has all of it.
const LONGEST_CELL: usize = 200;
/// What is saved goes through SalmOS as one text, and Sheets has to open it.
const LARGEST_FILE: usize = 5 * 1024 * 1024;

/// Some rows of an answer.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Page {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
    /// How many rows are before these.
    pub first: usize,
    /// There are rows after these.
    pub has_more: bool,
    /// How many rows the whole answer has, when somebody has counted them.
    pub total: Option<usize>,
}

/// The rows from `first` on. The error is for the person or the agent who wrote the question.
pub fn page(connection: &Connection, sql: &str, first: usize) -> Result<Page, String> {
    let mut statement = prepare(connection, sql)?;
    let mut page = Page { headers: headers(&statement), first, ..Page::default() };
    page.headers.truncate(MOST_COLUMNS);
    // When SQLite knows that a page is enough, it doesn't sort all the rest. This doesn't work for a few
    // questions, such as EXPLAIN.
    let limited = format!("SELECT * FROM ({}\n) LIMIT {}", plain(sql), first + PAGE + 1);
    if let Ok(limited) = connection.prepare(&limited) {
        statement = limited;
    }
    let mut rows = statement.raw_query();
    let mut place = 0;
    while let Some(row) = rows.next().map_err(problem)? {
        place += 1;
        if place <= first {
            continue;
        }
        if page.rows.len() == PAGE {
            page.has_more = true;
            break;
        }
        let cells = (0..page.headers.len()).map(|column| row.get_ref(column).map(shown));
        page.rows.push(cells.collect::<Result<_, _>>().map_err(problem)?);
    }
    if !page.has_more && (!page.rows.is_empty() || first == 0) {
        page.total = Some(first + page.rows.len());
    }
    Ok(page)
}

pub fn count(connection: &Connection, sql: &str) -> Result<usize, String> {
    prepare(connection, sql)?;
    let count = format!("SELECT count(*) FROM ({}\n)", plain(sql));
    let count: i64 = connection.query_row(&count, [], |row| row.get(0)).map_err(problem)?;
    Ok(count as usize)
}

/// Without its end, so that it can stand inside of another question. A line break has to follow, because the last line can
/// be a comment.
fn plain(sql: &str) -> &str {
    sql.trim().trim_end_matches(';')
}

/// The whole answer as a CSV text.
pub fn csv(connection: &Connection, sql: &str) -> Result<String, String> {
    let mut statement = prepare(connection, sql)?;
    let headers = headers(&statement);
    let mut text = String::new();
    add_line(&mut text, headers.iter().cloned());
    let mut rows = statement.raw_query();
    while let Some(row) = next(&mut rows)? {
        let cells = (0..headers.len()).map(|column| row.get_ref(column).map(whole));
        add_line(&mut text, cells.collect::<Result<Vec<_>, _>>().map_err(problem)?);
        if text.len() > LARGEST_FILE {
            return Err(
                "The answer has more than 5 MB. Ask for fewer rows or columns to save it.".into()
            );
        }
    }
    Ok(text)
}

fn next<'a, 'b>(rows: &'a mut Rows<'b>) -> Result<Option<&'a rusqlite::Row<'b>>, String> {
    rows.next().map_err(problem)
}

pub fn summary(connection: &Connection, table: &str, column: &str) -> Result<Summary, String> {
    let sql = format!("SELECT {} FROM {table}", quoted(column));
    let mut statement = connection.prepare(&sql).map_err(problem)?;
    let mut rows = statement.raw_query();
    let mut counter = Counter::default();
    while let Some(row) = next(&mut rows)? {
        counter.add(row.get_ref(0).map_err(problem)?);
    }
    Ok(counter.summary(table, column))
}

/// Only what reads. There is nothing to change here, so the answer to everything else would be confusing.
fn prepare<'a>(connection: &'a Connection, sql: &str) -> Result<Statement<'a>, String> {
    if sql.trim().is_empty() {
        return Err("There is no question yet.".into());
    }
    let statement = connection.prepare(sql).map_err(problem)?;
    if !statement.readonly() || statement.column_count() == 0 {
        return Err("Only questions work here, such as SELECT. The files never change.".into());
    }
    Ok(statement)
}

fn headers(statement: &Statement) -> Vec<String> {
    statement.column_names().map(String::from).collect()
}

fn problem(error: Error) -> String {
    match error {
        Error::MultipleStatement => "Ask one question at a time.".into(),
        Error::SqlInputError { msg, .. } | Error::SqliteFailure(_, Some(msg)) => msg,
        other => other.to_string(),
    }
}

/// A value on the page: in one line, and not too long.
pub fn shown(value: ValueRef) -> String {
    let text = match value {
        ValueRef::Real(value) => number(value),
        ValueRef::Blob(bytes) => format!("{} bytes", bytes.len()),
        value => whole(value),
    };
    let mut letters = text.chars();
    let mut cut: String = letters
        .by_ref()
        .take(LONGEST_CELL)
        .map(|letter| if letter.is_control() { ' ' } else { letter })
        .collect();
    if letters.next().is_some() {
        cut.push('…');
    }
    cut
}

/// All of a value.
fn whole(value: ValueRef) -> String {
    match value {
        ValueRef::Null => String::new(),
        ValueRef::Integer(value) => value.to_string(),
        ValueRef::Real(value) => value.to_string(),
        ValueRef::Text(bytes) => String::from_utf8_lossy(bytes).into_owned(),
        ValueRef::Blob(bytes) => bytes.iter().map(|byte| format!("{byte:02x}")).collect(),
    }
}

/// With as many digits as somebody reads.
pub fn number(value: f64) -> String {
    if value == 0.0 || !(0.001..1e15).contains(&value.abs()) {
        return value.to_string();
    }
    let text = format!("{value:.4}");
    text.trim_end_matches('0').trim_end_matches('.').into()
}

fn add_line(text: &mut String, cells: impl IntoIterator<Item = String>) {
    for (index, cell) in cells.into_iter().enumerate() {
        if index > 0 {
            text.push(',');
        }
        if cell.contains([',', '"', '\n', '\r', ';', '\t']) {
            text.push('"');
            text.push_str(&cell.replace('"', "\"\""));
            text.push('"');
        } else {
            text.push_str(&cell);
        }
    }
    text.push('\n');
}

#[cfg(test)]
#[path = "question_tests.rs"]
mod tests;

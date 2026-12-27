//! Opens files as tables of one small database in memory. The rows stay in the files.

use std::path::Path;

use rusqlite::config::DbConfig;
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};

use crate::csv::Csv;
use crate::parquet_file::Parquet;
use crate::source::{Column, Kind, Source, add_tables, clean_name, quoted};

/// The files that this app can open.
pub const ENDINGS: [&str; 6] = [".csv", ".tsv", ".parquet", ".db", ".sqlite", ".sqlite3"];
/// The first bytes of every SQLite file.
const SQLITE: &[u8] = b"SQLite format 3\0";
const PARQUET: &[u8] = b"PAR1";
/// The most that a window can show. A question can use more.
const MOST_TABLES: usize = 200;
const MOST_COLUMNS: usize = 300;

/// What the window shows about one table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Table {
    /// As it is written in a question, such as `trips`, or `shop.orders` when two files have a table with this name.
    pub name: String,
    pub path: String,
    pub columns: Vec<Column>,
    /// When the file says it.
    pub rows: Option<i64>,
    /// How many columns don't fit into a table.
    pub left_out: usize,
}

/// The database, and what is in it.
pub struct Tables {
    pub connection: Connection,
    pub list: Vec<Table>,
}

impl Tables {
    /// The error names the file.
    pub fn open(paths: &[String]) -> Result<Tables, String> {
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_URI;
        let database = Connection::open_in_memory_with_flags(flags);
        let connection = database.map_err(|error| error.to_string())?;
        // Nothing in a file of somebody else runs by itself.
        let settings = "PRAGMA temp_store = memory; PRAGMA trusted_schema = off;";
        connection.execute_batch(settings).map_err(|error| error.to_string())?;
        // Without this, a column with a typo in quotes would be a text, and the answer wrong.
        let is_strict = connection.set_db_config(DbConfig::SQLITE_DBCONFIG_DQS_DML, false);
        is_strict.map_err(|error| error.to_string())?;

        let (mut sources, mut names, mut all_names) = (Vec::new(), Vec::new(), Vec::new());
        let mut list = Vec::new();
        for path in paths {
            let with_path = |problem: String| format!("{path}: {problem}");
            let name = table_name(&connection, path, &all_names);
            all_names.push(name.clone());
            let start = first_bytes(path).map_err(with_path)?;
            if start.starts_with(SQLITE) {
                list.extend(attach(&connection, path, &name).map_err(with_path)?);
                continue;
            }
            let source = if start.starts_with(PARQUET) {
                Source::Parquet(Parquet::open(path).map_err(with_path)?.into())
            } else {
                Source::Csv(Csv::open(path).map_err(with_path)?)
            };
            let (rows, left_out) = match &source {
                Source::Parquet(parquet) => (Some(parquet.row_count), parquet.left_out),
                Source::Csv(_) => (None, 0),
            };
            let columns = source.columns().iter().take(MOST_COLUMNS).cloned().collect();
            list.push(Table { name: name.clone(), path: path.clone(), columns, rows, left_out });
            sources.push(source);
            names.push(name);
        }
        add_tables(&connection, sources, &names).map_err(|error| error.to_string())?;
        shorten_names(&mut list);
        Ok(Tables { connection, list })
    }
}

fn first_bytes(path: &str) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let file = std::fs::File::open(path).map_err(|error| error.to_string())?;
    let mut start = Vec::new();
    file.take(16).read_to_end(&mut start).map_err(|error| error.to_string())?;
    Ok(start)
}

/// A short name that needs no quotes: `2026-sales.csv` is `t2026_sales`.
fn table_name(connection: &Connection, path: &str, others: &[String]) -> String {
    let stem = Path::new(path).file_stem().map(|stem| stem.to_string_lossy().to_lowercase());
    let words = stem.unwrap_or_default();
    let words = words.split(|letter: char| !letter.is_ascii_alphanumeric());
    let words: Vec<&str> = words.filter(|word| !word.is_empty()).collect();
    let mut name = words.join("_");
    name.truncate(40);
    if !name.starts_with(|letter: char| letter.is_ascii_alphabetic()) {
        name.insert(0, 't');
    }
    // `main` and `temp` are the names of databases, and words such as `order` belong to the language.
    let is_free = |name: &str| {
        !["main", "temp", "file"].contains(&name)
            && !others.iter().any(|other| other == name)
            && is_plain(connection, name)
    };
    if is_free(&name) {
        return name;
    }
    (2..).map(|number| format!("{name}_{number}")).find(|name| is_free(name)).unwrap_or(name)
}

/// True when a name can stand in a question without quotes.
fn is_plain(connection: &Connection, name: &str) -> bool {
    let is_word = name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
    is_word && connection.prepare(&format!("SELECT 1 AS {name}")).is_ok()
}

/// A name as somebody would write it: with quotes only when it needs them.
pub fn written(connection: &Connection, name: &str) -> String {
    if is_plain(connection, name) { name.into() } else { quoted(name) }
}

/// `shop.orders` is only `orders`, when there is no other table with this name.
fn shorten_names(tables: &mut [Table]) {
    let short = |table: &Table| match table.name.split_once('.') {
        Some((_, name)) => name.to_string(),
        None => table.name.clone(),
    };
    let names: Vec<String> = tables.iter().map(short).collect();
    for (table, name) in tables.iter_mut().zip(&names) {
        if names.iter().filter(|other| other.eq_ignore_ascii_case(name)).count() == 1 {
            table.name.clone_from(name);
        }
    }
}

/// Adds a SQLite file with all of its tables. It is only read, and never locked, also while another program has it open.
fn attach(connection: &Connection, path: &str, name: &str) -> Result<Vec<Table>, String> {
    let is_plain = |byte: u8| byte.is_ascii_alphanumeric() || b"/._-".contains(&byte);
    let address: String = path
        .bytes()
        .map(|byte| match is_plain(byte) {
            true => char::from(byte).to_string(),
            false => format!("%{byte:02X}"),
        })
        .collect();
    let address = format!("file:{address}?mode=ro&immutable=1");
    let sql = format!("ATTACH ?1 AS {}", quoted(name));
    connection.execute(&sql, [address]).map_err(|error| error.to_string())?;

    let names = || -> rusqlite::Result<Vec<String>> {
        let mut found = connection.prepare(&format!(
            "SELECT name FROM {}.sqlite_schema WHERE type IN ('table', 'view') AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\'
             ORDER BY name LIMIT {MOST_TABLES}",
            quoted(name)
        ))?;
        found.query_map([], |row| row.get(0))?.collect()
    };
    let names = names().map_err(|error| error.to_string())?;
    // A table that SQLite can't read here, such as one of an extension, doesn't show.
    let tables = names.into_iter().filter_map(|table| {
        let columns = columns_of(connection, name, &table).ok()?;
        let name = format!("{name}.{}", written(connection, &table));
        (!columns.is_empty()).then(|| Table {
            name,
            path: path.into(),
            columns,
            rows: None,
            left_out: 0,
        })
    });
    Ok(tables.collect())
}

fn columns_of(connection: &Connection, file: &str, table: &str) -> rusqlite::Result<Vec<Column>> {
    let mut found =
        connection.prepare("SELECT name, type FROM pragma_table_info(?1, ?2) LIMIT ?3")?;
    let found = found.query_map((table, file, MOST_COLUMNS as i64), |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    let mut columns = Vec::new();
    for (index, column) in found.enumerate() {
        let (name, kind) = column?;
        // A name with a line break would look different here than in the file. It is rare enough.
        let name =
            if name.contains(char::is_control) { clean_name(&name, index, &columns) } else { name };
        columns.push(Column { name, kind: declared(&kind) });
    }
    Ok(columns)
}

/// What the maker of a SQLite table said about a column. The values can still be of any kind.
fn declared(kind: &str) -> Kind {
    let kind = kind.to_uppercase();
    let has = |words: &[&str]| words.iter().any(|word| kind.contains(word));
    if has(&["DATE", "TIME"]) {
        Kind::Date
    } else if has(&["INT", "REAL", "FLOA", "DOUB", "NUM", "DEC", "BOOL"]) {
        Kind::Number
    } else if has(&["BLOB"]) {
        Kind::Data
    } else {
        Kind::Text
    }
}

#[cfg(test)]
#[path = "tables_tests.rs"]
mod tests;

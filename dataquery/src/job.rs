//! The work beside the desktop: opening the files and asking them. It starts from nothing each time, so everything
//! that it needs is in the [`Job`].

use os_sdk::Around;
use serde::{Deserialize, Serialize};

use crate::question::{self, Page};
use crate::summary::Summary;
use crate::tables::{Table, Tables};

/// What `compute` gets. `turn` comes back in the answer, so that nobody takes an old answer for a new one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Input {
    pub turn: u64,
    pub paths: Vec<String>,
    pub job: Job,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Job {
    /// Finds out what is in the files, and asks the first question. Without one it is about all of the last file.
    Open {
        sql: String,
    },
    Ask {
        sql: String,
        first: usize,
    },
    Count {
        sql: String,
    },
    Column {
        table: String,
        column: String,
    },
    Save {
        sql: String,
    },
    /// Only ends what is going on.
    Stop,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Answer {
    pub turn: u64,
    pub found: Found,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Found {
    Tables {
        tables: Vec<Table>,
        sql: String,
        page: Page,
        problem: String,
    },
    Page(Page),
    Total(usize),
    Summary(Summary),
    Csv(String),
    Nothing,
    /// For the person or the agent who asked.
    Problem(String),
}

pub fn compute(input: Input, _: &Around) -> Result<Answer, String> {
    let found = find(&input).unwrap_or_else(Found::Problem);
    Ok(Answer { turn: input.turn, found })
}

fn find(input: &Input) -> Result<Found, String> {
    if input.job == Job::Stop {
        return Ok(Found::Nothing);
    }
    let Tables { connection, list } = Tables::open(&input.paths)?;
    Ok(match &input.job {
        Job::Open { sql } => {
            let sql =
                if sql.trim().is_empty() { all_of_last(&list, &input.paths) } else { sql.clone() };
            // A question that doesn't work must not keep the files closed.
            let (page, problem) = match question::page(&connection, &sql, 0) {
                Ok(page) => (page, String::new()),
                Err(problem) => (Page::default(), problem),
            };
            Found::Tables { tables: list, sql, page, problem }
        }
        Job::Ask { sql, first } => Found::Page(question::page(&connection, sql, *first)?),
        Job::Count { sql } => Found::Total(question::count(&connection, sql)?),
        Job::Column { table, column } => {
            Found::Summary(question::summary(&connection, table, column)?)
        }
        Job::Save { sql } => Found::Csv(question::csv(&connection, sql)?),
        Job::Stop => Found::Nothing,
    })
}

/// All rows of the first table in the file that was opened last.
fn all_of_last(tables: &[Table], paths: &[String]) -> String {
    let table = tables.iter().find(|table| Some(&table.path) == paths.last());
    table.map_or_else(String::new, all_of)
}

pub fn all_of(table: &Table) -> String {
    format!("SELECT * FROM {}", table.name)
}

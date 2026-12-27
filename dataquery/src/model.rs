//! What the window knows, and what happens with each message.

use os_sdk::{Around, Command, Message};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::job::{Answer, Found, Input, Job, all_of};
use crate::question::{PAGE, Page};
use crate::summary::Summary;
use crate::tables::{ENDINGS, Table};
use crate::values::clock;

/// More files would not fit into one window.
const MOST_FILES: usize = 20;
/// How far one click goes through the columns of a wide answer.
pub const COLUMN_STEP: usize = 4;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Model {
    /// The files that are open. The next window opens them again.
    pub paths: Vec<String>,
    pub tables: Vec<Table>,
    /// What is in the field for the question.
    pub sql: String,
    /// The question that `page` answers.
    pub asked: String,
    pub page: Page,
    /// The first column that shows, in an answer with many.
    pub first_column: usize,
    pub side: Side,
    /// What the program works on beside the desktop.
    pub job: Option<Job>,
    /// Counts the jobs.
    pub turn: u64,
    pub problem: String,
    /// The file that the answer was saved to.
    pub saved: String,
    /// All files of the workspace that this app can open.
    pub files: Vec<String>,
    /// The person looks for one more file.
    pub is_choosing: bool,
}

/// What is at the right of the rows.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    #[default]
    Nothing,
    Chart,
    Column(Summary),
    /// All of one row, by its place on the page.
    Row(usize),
}

pub fn init(_: &Around) -> Model {
    Model::default()
}

pub fn update(model: &mut Model, message: &Message, around: &Around) -> Vec<Command> {
    let text = |name: &str| message.text(name).unwrap_or_default().to_string();
    let index = message.index("index");
    match message.msg_type.as_str() {
        "opened" => {
            // A new window has only the question that it remembers.
            if model.sql.is_empty() {
                model.sql = model.asked.clone();
            }
            if !model.paths.is_empty() {
                return vec![model.start(Job::Open { sql: model.asked.clone() })];
            }
        }
        // It also comes when the window opens.
        "files_changed" if model.shows_files() => return find_files(),
        "files_found" => model.add_found(message),

        "file" => {
            let path = index.and_then(|index| model.files.get(index)).cloned();
            return path.map_or_else(Vec::new, |path| model.open(path));
        }
        "open_file" => return model.open(text("path")),
        "add_file" => {
            model.is_choosing = true;
            return find_files();
        }
        "back" => model.is_choosing = false,
        "close_files" => {
            let turn = model.turn;
            *model = Model { files: std::mem::take(&mut model.files), turn, ..Model::default() };
            return [vec![model.start(Job::Stop)], find_files()].concat();
        }

        "sql" => model.sql = text("value"),
        "run" => return model.ask(model.sql.clone(), 0),
        "ask" => return model.ask(text("sql"), 0),
        "next" if model.page.has_more => {
            return model.ask(model.asked.clone(), model.page.first + PAGE);
        }
        "previous" => {
            return model.ask(model.asked.clone(), model.page.first.saturating_sub(PAGE));
        }
        "stop" => return vec![model.start(Job::Stop)],

        "field" => match index.and_then(|index| model.field(index)) {
            Some((table, None)) => return model.ask(all_of(&table), 0),
            Some((table, Some(column))) => return vec![model.look(table.name, column)],
            None => {}
        },
        "show_column" => return vec![model.look(text("table"), text("column"))],
        "row" => model.side = index.map_or(Side::Nothing, Side::Row),
        "chart" => {
            model.side = if model.side == Side::Chart { Side::Nothing } else { Side::Chart };
        }
        "show_chart" => {
            let is_on = message.payload["is_on"] != false;
            model.side = if is_on { Side::Chart } else { Side::Nothing };
        }
        "close_side" => model.side = Side::Nothing,
        "columns_left" => model.first_column = model.first_column.saturating_sub(COLUMN_STEP),
        "columns_right" if model.first_column + COLUMN_STEP < model.page.headers.len() => {
            model.first_column += COLUMN_STEP;
        }

        "save" if !model.asked.is_empty() => {
            return vec![model.start(Job::Save { sql: model.asked.clone() })];
        }
        "file_written" => model.saved = text("path"),
        "open_saved" if !model.saved.is_empty() => {
            return vec![Command::OpenPath { path: model.saved.clone(), line: None }];
        }

        "computed" => {
            let answer = serde_json::from_value::<Answer>(message.payload["answer"].clone());
            if let Ok(answer) = answer
                && answer.turn == model.turn
            {
                return model.take(answer.found, around);
            }
        }
        // SalmOS shows the error on the window.
        "effect_failed" if message.payload["cmd"] == "compute" => model.job = None,
        _ => {}
    }
    Vec::new()
}

/// Looks for all files that this app can open. Each ending has an answer of its own.
fn find_files() -> Vec<Command> {
    let find = |ending: &str| Command::FindFiles {
        path: ".".into(),
        words: ending.into(),
        every_line: false,
    };
    // `.sqlite` also finds `.sqlite3`.
    ENDINGS.iter().filter(|ending| **ending != ".sqlite3").map(|ending| find(ending)).collect()
}

impl Model {
    pub fn shows_files(&self) -> bool {
        self.paths.is_empty() || self.is_choosing
    }

    /// The table in this line of the list, and the column if it is one.
    fn field(&self, index: usize) -> Option<(Table, Option<String>)> {
        let mut index = index;
        for table in &self.tables {
            if index <= table.columns.len() {
                let column = index.checked_sub(1).map(|column| table.columns[column].name.clone());
                return Some((table.clone(), column));
            }
            index -= table.columns.len() + 1;
        }
        None
    }

    /// Starts a job, which ends the one before.
    fn start(&mut self, job: Job) -> Command {
        self.turn += 1;
        self.problem.clear();
        self.saved.clear();
        let files = if job == Job::Stop { Vec::new() } else { self.paths.clone() };
        self.job = (job != Job::Stop).then(|| job.clone());
        let input = Input { turn: self.turn, paths: files.clone(), job };
        Command::Compute { files, input: json!(input) }
    }

    fn open(&mut self, path: String) -> Vec<Command> {
        let ending = path.to_lowercase();
        if !ENDINGS.iter().any(|it| ending.ends_with(it)) {
            self.problem = format!("DataQuery opens these files: {}", ENDINGS.join(", "));
            return Vec::new();
        }
        self.is_choosing = false;
        if !self.paths.contains(&path) {
            if self.paths.len() == MOST_FILES {
                self.problem = format!("{MOST_FILES} files are the most that can be open.");
                return Vec::new();
            }
            self.paths.push(path);
        }
        vec![self.start(Job::Open { sql: String::new() })]
    }

    fn ask(&mut self, sql: String, first: usize) -> Vec<Command> {
        if self.paths.is_empty() || sql.trim().is_empty() {
            return Vec::new();
        }
        // Going through the pages leaves alone what somebody writes meanwhile.
        if first == 0 {
            self.sql.clone_from(&sql);
        }
        vec![self.start(Job::Ask { sql, first })]
    }

    fn look(&mut self, table: String, column: String) -> Command {
        self.start(Job::Column { table, column })
    }

    fn add_found(&mut self, message: &Message) {
        let Some(ending) = message.text("words") else { return };
        let is_one = |path: &str| {
            let path = path.to_lowercase();
            ENDINGS.iter().any(|it| it.starts_with(ending) && path.ends_with(it))
        };
        self.files.retain(|path| !is_one(path));
        for found in message.payload["found"].as_array().into_iter().flatten() {
            let is_name = found["is_dir"] != true && found["line"].is_null();
            if let Some(path) = found["path"].as_str()
                && is_name
                && is_one(path)
            {
                self.files.push(path.into());
            }
        }
        self.files.sort();
        self.files.dedup();
    }

    /// Takes the answer of a job.
    fn take(&mut self, found: Found, around: &Around) -> Vec<Command> {
        let job = self.job.take();
        match found {
            Found::Tables { tables, sql, page, problem } => {
                self.tables = tables;
                self.sql.clone_from(&sql);
                self.problem = problem;
                return self.show(sql, page);
            }
            Found::Page(page) => {
                if let Some(Job::Ask { sql, .. }) = job {
                    return self.show(sql, page);
                }
            }
            Found::Total(total) => self.page.total = Some(total),
            Found::Summary(summary) => self.side = Side::Column(summary),
            Found::Csv(content) => {
                let path = self.path_for_answer(around);
                return vec![Command::WriteFile { path, content }];
            }
            Found::Nothing => {}
            Found::Problem(problem) => {
                // A file that can't be opened would be in the way of all others.
                if let Some(Job::Open { .. }) = job {
                    self.paths.retain(|path| !problem.starts_with(&format!("{path}: ")));
                    self.problem = problem;
                    if !self.paths.is_empty() && self.tables.is_empty() {
                        let problem = std::mem::take(&mut self.problem);
                        let command = self.start(Job::Open { sql: String::new() });
                        self.problem = problem;
                        return vec![command];
                    }
                    return Vec::new();
                }
                self.problem = problem;
            }
        }
        Vec::new()
    }

    fn show(&mut self, sql: String, mut page: Page) -> Vec<Command> {
        if sql == self.asked {
            page.total = page.total.or(self.page.total);
        } else {
            self.first_column = 0;
        }
        if self.side != Side::Chart {
            self.side = Side::Nothing;
        }
        (self.asked, self.page) = (sql, page);
        // The rows are there already. How many there are comes later, and never keeps anybody waiting.
        if self.page.has_more && self.page.total.is_none() {
            return vec![self.start(Job::Count { sql: self.asked.clone() })];
        }
        Vec::new()
    }

    /// A new file beside the first one that is open. The time in its name keeps it from taking the place of another one.
    fn path_for_answer(&self, around: &Around) -> String {
        let first = self.paths.first().map_or("answer", String::as_str);
        let stem = first.rfind('.').map_or(first, |end| &first[..end]);
        let here = around.now_ms as i64 + i64::from(around.utc_offset) * 60_000;
        let time = clock(here).replace(':', "").replace(' ', "-");
        format!("{stem}-{time}.csv")
    }
}

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;

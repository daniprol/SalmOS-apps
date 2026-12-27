//! DataQuery: questions about large CSV, Parquet and SQLite files, in SQL or through your agent.
//!
//! The rows never get into the model of the app. It asks SalmOS to `compute`: this program starts once more beside
//! the desktop, reads what a question needs from the files, and answers with one page of rows.
//!
//! - [`model`]: what the window knows, and what happens with each message.
//! - [`view`] and [`side`]: the window, and what is at the right of the rows.
//! - [`job`]: the work beside the desktop. The rest is only used there.
//! - [`tables`]: opens the files as tables of SQLite. [`question`] asks them, and [`summary`] says what is in a column.
//! - [`source`]: how SQLite goes through a file, with [`csv`] and [`parquet_file`] as the two readers. [`guess`] finds out
//!   how a CSV file is written.

mod csv;
mod file_parts;
mod guess;
mod job;
mod model;
mod parquet_file;
mod question;
mod side;
mod source;
mod summary;
mod tables;
#[cfg(test)]
mod test_files;
mod values;
mod view;

use os_sdk::{About, IconName, run_and_compute};

const ABOUT: About = About {
    title: "DataQuery",
    icon: Some(IconName::Search),
    may: &["fs_read", "fs_write"],
    messages: &["opened", "files_changed", "open_file", "ask", "show_column", "show_chart"],
    fields: &[
        (
            "open_file",
            &[(
                "path",
                "a .csv, .tsv, .parquet, .db or .sqlite file. It opens beside those that are open",
            )],
        ),
        (
            "ask",
            &[(
                "sql",
                "one SELECT in the SQL of SQLite. The tables and columns are in `tables` of the model. The answer comes into `page`, \
                 200 rows at a time, so let the question count, group and sort instead of reading rows",
            )],
        ),
        (
            "show_column",
            &[("table", "as in `tables`"), ("column", "its name, to see what is in it")],
        ),
        (
            "show_chart",
            &[(
                "is_on",
                "true for a chart of the page: words in the first column, numbers in others",
            )],
        ),
    ],
    remember: &["paths", "asked"],
};

fn main() {
    run_and_compute(ABOUT, model::init, model::update, view::window, job::compute);
}

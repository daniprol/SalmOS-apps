//! What `tests.lua` can't see: answers that come late, and what a person does meanwhile.

use os_sdk::{Around, Command, Message};
use serde_json::{Value, json};

use super::*;

fn around() -> Around {
    serde_json::from_value(
        json!({ "now_ms": 1_798_329_600_000_u64, "utc_offset": 90, "language": "en" }),
    )
    .unwrap()
}

fn send(model: &mut Model, msg_type: &str, payload: Value) -> Vec<Command> {
    let message =
        json!({ "actor": "human", "window_id": "it", "msg_type": msg_type, "payload": payload });
    let message: Message = serde_json::from_value(message).unwrap();
    update(model, &message, &around())
}

fn answer(model: &mut Model, turn: u64, found: Found) -> Vec<Command> {
    send(model, "computed", json!({ "answer": Answer { turn, found } }))
}

/// A window with one file, whose first page is there.
fn opened() -> Model {
    let mut model = Model::default();
    let commands = send(&mut model, "open_file", json!({ "path": "a/trips.csv" }));
    assert!(matches!(&commands[..], [Command::Compute { files, .. }] if files == &["a/trips.csv"]));
    let page = Page { headers: vec!["id".into()], rows: vec![vec!["1".into()]], ..Page::default() };
    let sql = "SELECT * FROM trips".to_string();
    answer(&mut model, 1, Found::Tables { tables: Vec::new(), sql, page, problem: String::new() });
    model
}

#[test]
fn an_answer_that_comes_late_changes_nothing() {
    let mut model = opened();
    send(&mut model, "ask", json!({ "sql": "SELECT 1" }));
    send(&mut model, "ask", json!({ "sql": "SELECT 2" }));
    let page = |cell: &str| Page {
        headers: vec!["it".into()],
        rows: vec![vec![cell.into()]],
        ..Page::default()
    };
    answer(&mut model, 2, Found::Page(page("1")));
    assert_eq!((model.asked.as_str(), model.job.is_some()), ("SELECT * FROM trips", true));
    answer(&mut model, 3, Found::Page(page("2")));
    assert_eq!((model.asked.as_str(), model.page.rows[0][0].as_str()), ("SELECT 2", "2"));
    assert_eq!(model.job, None);
}

#[test]
fn counts_the_rows_only_when_there_are_more() {
    let mut model = opened();
    send(&mut model, "ask", json!({ "sql": "SELECT 1" }));
    let commands = answer(&mut model, 2, Found::Page(Page { has_more: true, ..Page::default() }));
    assert!(matches!(&commands[..], [Command::Compute { .. }]));
    assert!(matches!(model.job, Some(Job::Count { .. })));
    answer(&mut model, 3, Found::Total(5000));
    // The next page keeps the number.
    send(&mut model, "next", json!({}));
    let more = Page { has_more: true, first: PAGE, ..Page::default() };
    assert!(answer(&mut model, 4, Found::Page(more)).is_empty());
    assert_eq!(model.page.total, Some(5000));
}

#[test]
fn a_file_that_does_not_open_is_not_in_the_way() {
    let mut model = opened();
    send(&mut model, "open_file", json!({ "path": "bad.db" }));
    answer(&mut model, 2, Found::Problem("bad.db: file is not a database".into()));
    assert_eq!(model.paths, ["a/trips.csv"]);
    assert!(model.problem.contains("not a database"));
    assert!(send(&mut model, "open_file", json!({ "path": "photo.png" })).is_empty());
}

#[test]
fn a_saved_answer_gets_a_new_name() {
    let mut model = opened();
    send(&mut model, "save", json!({}));
    let commands = answer(&mut model, 2, Found::Csv("id\n1\n".into()));
    let path = "a/trips-2026-12-27-013000.csv".to_string();
    assert_eq!(commands, [Command::WriteFile { path, content: "id\n1\n".into() }]);
}

#[test]
fn stop_and_errors_end_the_work() {
    let mut model = opened();
    for (msg_type, payload) in [("stop", json!({})), ("effect_failed", json!({ "cmd": "compute" }))]
    {
        send(&mut model, "run", json!({}));
        assert!(model.job.is_some());
        send(&mut model, msg_type, payload);
        assert_eq!(model.job, None);
    }
}

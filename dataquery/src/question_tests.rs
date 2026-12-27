//! Asks a small and a long table.

use super::*;
use crate::tables::Tables;
use crate::test_files::TestFiles;

fn trips(rows: usize) -> (TestFiles, Tables) {
    let mut text = String::from("id,city,fare,note\n");
    for id in 0..rows {
        let city = ["Rome", "Oslo", "Rome", "Lima"][id % 4];
        let fare = if id % 10 == 0 { String::new() } else { format!("{}.5", id % 7) };
        text += &format!("{id},{city},{fare},\"a, \"\"b\"\"\"\n");
    }
    let files = TestFiles::with("trips.csv", text);
    let tables = Tables::open(&[files.path("trips.csv")]).unwrap();
    (files, tables)
}

#[test]
fn answers_page_by_page() {
    let (_files, tables) = trips(450);
    let sql = "SELECT id FROM trips ORDER BY id";
    let ask = |first| page(&tables.connection, sql, first).unwrap();
    let first = ask(0);
    assert_eq!((first.rows.len(), first.has_more, first.total), (PAGE, true, None));
    let last = ask(400);
    assert_eq!((last.rows.len(), last.has_more, last.total), (50, false, Some(450)));
    assert_eq!(last.rows[0], ["400"]);
    assert_eq!(ask(1000), Page { headers: vec!["id".into()], first: 1000, ..Page::default() });
    assert_eq!(
        count(&tables.connection, &format!("{sql}; -- all of them")),
        Err("near \";\": syntax error".into())
    );
    assert_eq!(count(&tables.connection, &format!("{sql} -- all of them")), Ok(450));
    assert_eq!(count(&tables.connection, &format!("{sql};\n")), Ok(450));
}

#[test]
fn keeps_the_order_and_the_names_of_the_question() {
    let (_files, tables) = trips(450);
    let sql = "SELECT city, id, id, count(*) OVER () FROM trips ORDER BY city, id DESC -- sorted";
    let page = page(&tables.connection, sql, 100).unwrap();
    assert_eq!(page.headers, ["city", "id", "id", "count(*) OVER ()"]);
    let rows: Vec<_> = page.rows.iter().map(|row| (row[0].clone(), row[1].clone())).collect();
    assert_eq!(rows[0], ("Lima".into(), "47".into()));
    assert_eq!(rows[12], ("Oslo".into(), "449".into()));
    assert!(super::page(&tables.connection, "EXPLAIN SELECT 1", 0).is_ok());
}

#[test]
fn says_what_is_wrong_with_a_question() {
    let (_files, tables) = trips(3);
    let problem = |sql: &str| page(&tables.connection, sql, 0).unwrap_err();
    assert_eq!(problem("SELECT town FROM trips"), "no such column: town");
    assert!(problem("SELEC 1").contains("syntax error"));
    assert_eq!(problem("SELECT 1; SELECT 2"), "Ask one question at a time.");
    // Not a text with this word, as in an ordinary SQLite.
    assert!(problem("SELECT \"town\" FROM trips").contains("no such column"));
    for sql in
        ["DROP TABLE trips", "CREATE TABLE a (b)", "INSERT INTO trips VALUES (1,2,3,4)", "-- hi"]
    {
        assert!(!problem(sql).is_empty(), "{sql}");
    }
}

#[test]
fn cells_on_the_page_are_short_and_in_one_line() {
    let (_files, tables) = trips(1);
    let sql = "SELECT 'a\nb', printf('%.*c', 500, 'x'), 1.0 / 3, 2.0, 1e-9, NULL, x'0102', 1e300";
    let page = page(&tables.connection, sql, 0).unwrap();
    let row = &page.rows[0];
    assert_eq!((row[0].as_str(), row[1].chars().count()), ("a b", LONGEST_CELL + 1));
    assert_eq!(row[2..7], ["0.3333", "2", "0.000000001", "", "2 bytes"]);
}

#[test]
fn saves_all_rows_with_all_of_their_digits() {
    let (_files, tables) = trips(2);
    let sql = "SELECT id, city AS \"the, city\", id / 3.0 AS part, note FROM trips";
    let text = "id,\"the, city\",part,note\n0,Rome,0,\"a, \"\"b\"\"\"\n1,Oslo,0.3333333333333333,\"a, \"\"b\"\"\"\n";
    assert_eq!(csv(&tables.connection, sql).unwrap(), text);
    let long = "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n) SELECT i, 'some words' FROM n";
    assert!(csv(&tables.connection, long).unwrap_err().contains("5 MB"));
}

#[test]
fn summarizes_a_column() {
    let (_files, tables) = trips(40);
    let city = summary(&tables.connection, "trips", "city").unwrap();
    assert_eq!((city.rows, city.empty, city.different), (40, 0, 3));
    assert_eq!(
        (city.least.as_str(), city.most.as_str(), city.average.as_str()),
        ("Lima", "Rome", "")
    );
    assert_eq!(city.top[0], ("Rome".into(), 20));
    let fare = summary(&tables.connection, "trips", "fare").unwrap();
    assert_eq!((fare.empty, fare.least.as_str(), fare.most.as_str()), (4, "0.5", "6.5"));
    assert_eq!(fare.average, "3.3889");
    assert!(summary(&tables.connection, "trips", "no\"thing").is_err());
}

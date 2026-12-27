//! Opens several files as tables of one database.

use super::*;
use crate::question::page;
use crate::test_files::TestFiles;

fn shop(files: &TestFiles) -> String {
    let path = files.path("my shop?.db");
    let shop = Connection::open(&path).unwrap();
    shop.execute_batch(
        "CREATE TABLE customers (id INTEGER PRIMARY KEY, name TEXT, since DATE, photo BLOB);
         INSERT INTO customers VALUES (1, 'Ana', '2024-02-01', x'0102'), (2, 'Bo', NULL, NULL);
         CREATE TABLE \"order\" (customer INT, price REAL);
         INSERT INTO \"order\" VALUES (1, 9.5), (1, 20), (2, 7);
         CREATE VIEW best AS SELECT customer, sum(price) AS total FROM \"order\" GROUP BY customer;",
    )
    .unwrap();
    path
}

#[test]
fn asks_files_of_several_kinds_together() {
    let files = TestFiles::with("2026 cities.csv", "name,city\nAna,Rome\nBo,Oslo\n");
    let paths = [shop(&files), files.path("2026 cities.csv")];
    let tables = Tables::open(&paths).unwrap();
    let names: Vec<_> = tables.list.iter().map(|table| table.name.as_str()).collect();
    assert_eq!(names, ["best", "customers", "\"order\"", "t2026_cities"]);
    let kinds: Vec<_> = tables.list[1].columns.iter().map(|it| it.kind).collect();
    assert_eq!(kinds, [Kind::Number, Kind::Text, Kind::Date, Kind::Data]);

    let sql = "SELECT city, sum(price) FROM customers JOIN t2026_cities USING (name)
        JOIN \"order\" ON customer = customers.id GROUP BY city ORDER BY 2 DESC";
    let page = page(&tables.connection, sql, 0).unwrap();
    assert_eq!(page.rows, [["Rome", "29.5"], ["Oslo", "7"]]);
}

#[test]
fn only_names_that_clash_have_their_file() {
    let files = TestFiles::with("best.csv", "a\n1\n");
    let tables = Tables::open(&[shop(&files), files.path("best.csv")]).unwrap();
    let names: Vec<_> = tables.list.iter().map(|table| table.name.as_str()).collect();
    assert_eq!(names, ["my_shop.best", "customers", "\"order\"", "best"]);
    let page = page(&tables.connection, "SELECT total FROM my_shop.best, best", 0).unwrap();
    assert_eq!(page.rows, [["29.5"], ["7"]]);
}

#[test]
fn names_never_need_quotes_and_never_clash() {
    let files = TestFiles::default();
    std::fs::create_dir(files.path("b")).unwrap();
    let paths = ["order.csv", "b/order.csv", "main.csv", "ñ.csv", "a;drop table x.csv"];
    let paths = paths.map(|path| files.path(path));
    for path in &paths {
        std::fs::write(path, "a,b\n1,2\n").unwrap();
    }
    let tables = Tables::open(&paths).unwrap();
    let names: Vec<_> = tables.list.iter().map(|table| table.name.as_str()).collect();
    assert_eq!(names, ["order_2", "order_3", "main_2", "t", "a_drop_table_x"]);
    for name in names {
        let page = page(&tables.connection, &format!("SELECT b FROM {name}"), 0).unwrap();
        assert_eq!(page.rows, [["2"]]);
    }
}

#[test]
fn more_columns_than_the_mask_of_sqlite_are_all_read() {
    let line =
        |start: usize| (0..100).map(|at| (start + at).to_string()).collect::<Vec<_>>().join(",");
    let names = (0..100).map(|at| format!("c{at}")).collect::<Vec<_>>().join(",");
    let files = TestFiles::with("wide.csv", format!("{names}\n{}\n{}\n", line(0), line(1000)));
    let tables = Tables::open(&[files.path("wide.csv")]).unwrap();
    let page = page(&tables.connection, "SELECT c2, c63, c99 FROM wide", 0).unwrap();
    assert_eq!(page.rows, [["2", "63", "99"], ["1002", "1063", "1099"]]);
}

#[test]
fn the_error_names_the_file() {
    let files = TestFiles::with("a.db", [SQLITE, &[7; 200]].concat());
    let path = files.path("a.db");
    let problem = Tables::open(std::slice::from_ref(&path)).err().unwrap();
    assert!(problem.starts_with(&format!("{path}: ")), "{problem}");
    let gone = Tables::open(&[files.path("gone.csv")]).err().unwrap();
    assert!(gone.contains("gone.csv: "), "{gone}");
}

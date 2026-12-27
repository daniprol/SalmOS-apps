//! Reads small CSV files as people and programs write them.

use super::*;
use crate::test_files::TestFiles;

/// The columns of a file with this text, and all of its rows.
#[track_caller]
fn read(text: impl AsRef<[u8]>) -> (String, Vec<String>) {
    let files = TestFiles::with("data.csv", text);
    let csv = Csv::open(&files.path("data.csv")).unwrap();
    let columns: Vec<_> =
        csv.columns.iter().map(|it| format!("{} {}", it.name, it.kind.word())).collect();
    let mut rows = csv.rows(columns.len()).unwrap();
    let mut lines = Vec::new();
    while rows.next().unwrap() {
        let cells: Vec<_> = (0..columns.len()).map(|column| shown(rows.cell(column))).collect();
        lines.push(cells.join("|"));
    }
    (columns.join(", "), lines)
}

fn shown(cell: Cell) -> String {
    match cell {
        Cell::Nothing => "-".into(),
        Cell::Whole(number) => number.to_string(),
        Cell::Real(number) => format!("{number:?}"),
        Cell::Text(text) => format!("'{text}'"),
        Cell::Data(_) => "data".into(),
    }
}

#[test]
fn finds_names_and_kinds() {
    let (columns, rows) =
        read("id,day,price,code\n1,2026-05-01,2.5,007\n2,2026-05-02,,008\n3,2026-05-03,NA,+34\n");
    assert_eq!(columns, "id number, day date, price number, code text");
    assert_eq!(
        rows,
        ["1|'2026-05-01'|2.5|'007'", "2|'2026-05-02'|-|'008'", "3|'2026-05-03'|-|'+34'"]
    );
}

#[test]
fn reads_cells_in_quotes() {
    let text = "name,note\r\n\"Costa, Eva\",\"two\nlines\"\r\n\"5\"\" pipe\",3\" pipe\r\n\r\n,\"\"";
    let rows = ["'Costa, Eva'|'two\nlines'", "'5\" pipe'|'3\" pipe'", "-|-"];
    assert_eq!(read(text), ("name text, note text".into(), rows.map(String::from).to_vec()));
}

#[test]
fn reads_what_a_spreadsheet_in_europe_saves() {
    let (columns, rows) =
        read("\u{feff}Ciudad;Precio;Gente\nRoma;1.234,5;2.748.109\nOslo;-3,25;12\n");
    assert_eq!(columns, "Ciudad text, Precio number, Gente number");
    assert_eq!(rows, ["'Roma'|1234.5|2748109.0", "'Oslo'|-3.25|12"]);
    // An old Windows writes each letter as one byte.
    assert_eq!(read(b"a;b\nEspa\xf1a;1\n").1, ["'España'|1"]);
}

#[test]
fn every_column_gets_a_name_of_its_own() {
    assert_eq!(
        read(",a,A,\"b\n c\"\nx,1,2,3,4\n").0,
        "column_1 text, a number, A_2 number, b c number, column_5 number"
    );
    // Without names, the first row is data.
    let (columns, rows) = read("1,Rome\n2,Oslo\n");
    assert_eq!((columns.as_str(), rows.len()), ("column_1 number, column_2 text", 2));
}

#[test]
fn rows_may_be_too_short_or_cut_off() {
    let (_, rows) = read("a,b\n1\n2,x,y\n3,\"never closed\n4,z\n");
    assert_eq!(rows, ["1|-|-", "2|'x'|'y'", "3|'never closed\n4,z\n'|-"]);
}

/// However the file is cut into parts, and however few columns are wanted, the rows are the same.
#[test]
fn long_files_are_read_in_parts() {
    let mut text = String::from("number,words,more\n");
    for number in 0..20_000 {
        let _ = std::fmt::Write::write_fmt(
            &mut text,
            format_args!(
                "{number},\"{}\n\"\"x\"\", \",end {number}\n",
                "word ".repeat(number % 17)
            ),
        );
    }
    let files = TestFiles::with("long.csv", &text);
    assert!(text.len() > 3 * BUFFER);
    let csv = Csv::open(&files.path("long.csv")).unwrap();
    for wanted in 0..=3 {
        let mut rows = csv.rows(wanted).unwrap();
        for number in 0..20_000_i64 {
            assert!(rows.next().unwrap());
            if wanted > 0 {
                assert_eq!(rows.cell(0), Cell::Whole(number));
            }
            if wanted > 2 {
                assert_eq!(rows.cell(2), Cell::Text(format!("end {number}").into()));
            }
        }
        assert!(!rows.next().unwrap());
    }
}

#[test]
fn says_what_is_wrong_with_a_file() {
    let problem = |bytes: &[u8]| {
        let files = TestFiles::with("bad.csv", bytes);
        Csv::open(&files.path("bad.csv")).unwrap_err()
    };
    assert!(problem(b"").contains("nothing"));
    assert!(problem(b"\xff\xfea\0,\0").contains("UTF-16"));
    assert!(problem(b"a,\0b").contains("not a text"));
    let endless = [b"a,b\n1,\"".as_slice(), &vec![b'x'; LONGEST_ROW + BUFFER]].concat();
    let files = TestFiles::with("endless.csv", endless);
    let csv = Csv {
        path: files.path("endless.csv"),
        ..Csv::open(&TestFiles::with("a.csv", "a,b\n1,2\n").path("a.csv")).unwrap()
    };
    assert!(csv.rows(2).unwrap().next().unwrap_err().contains("quote"));
}

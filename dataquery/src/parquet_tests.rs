//! Writes Parquet files, and reads them again.

use std::fs::File;
use std::sync::Arc;

use parquet::basic::{Compression, ZstdLevel};
use parquet::column::writer::ColumnWriter;
use parquet::file::properties::WriterProperties;
use parquet::file::writer::SerializedFileWriter;
use parquet::schema::parser::parse_message_type;

use super::*;
use crate::test_files::TestFiles;

const SCHEMA: &str = "message trips {
    REQUIRED INT64 id;
    OPTIONAL BYTE_ARRAY city (UTF8);
    OPTIONAL DOUBLE fare;
    REQUIRED INT64 at (TIMESTAMP(MILLIS,true));
    REPEATED INT32 seats;
}";

/// Two groups of rows, each longer than one batch. Every third city is missing.
fn write(path: &str, compression: Compression) {
    let schema = Arc::new(parse_message_type(SCHEMA).unwrap());
    let properties = WriterProperties::builder().set_compression(compression).build();
    let file = File::create(path).unwrap();
    let mut writer = SerializedFileWriter::new(file, schema, Arc::new(properties)).unwrap();
    for group in 0..2 {
        let ids: Vec<i64> = (0..3000).map(|row| group * 3000 + row).collect();
        let mut group = writer.next_row_group().unwrap();
        let mut place = 0;
        while let Some(mut column) = group.next_column().unwrap() {
            place += 1;
            match (column.untyped(), place) {
                (ColumnWriter::Int64ColumnWriter(it), 1) => {
                    it.write_batch(&ids, None, None).unwrap();
                }
                (ColumnWriter::Int64ColumnWriter(it), _) => {
                    let times: Vec<i64> = ids.iter().map(|id| id * 1000).collect();
                    it.write_batch(&times, None, None).unwrap();
                }
                (ColumnWriter::ByteArrayColumnWriter(it), _) => {
                    let is_there: Vec<i16> = ids.iter().map(|id| i16::from(id % 3 != 0)).collect();
                    let cities = ids.iter().filter(|id| *id % 3 != 0);
                    let cities: Vec<_> =
                        cities.map(|id| ByteArray::from(format!("city {id}").as_str())).collect();
                    it.write_batch(&cities, Some(&is_there), None).unwrap();
                }
                (ColumnWriter::DoubleColumnWriter(it), _) => {
                    it.write_batch(&[], Some(&vec![0; ids.len()]), None).unwrap();
                }
                (ColumnWriter::Int32ColumnWriter(it), _) => {
                    let none = vec![0; ids.len()];
                    it.write_batch(&[], Some(&none), Some(&none)).unwrap();
                }
                _ => panic!("no such column"),
            }
            column.close().unwrap();
        }
        group.close().unwrap();
    }
    writer.close().unwrap();
}

#[test]
fn reads_what_was_written() {
    let zstd = Compression::ZSTD(ZstdLevel::default());
    let gzip = Compression::GZIP(Default::default());
    let brotli = Compression::BROTLI(Default::default());
    for compression in
        [Compression::UNCOMPRESSED, Compression::SNAPPY, gzip, zstd, Compression::LZ4_RAW, brotli]
    {
        let files = TestFiles::default();
        write(&files.path("trips.parquet"), compression);
        let parquet = Parquet::open(&files.path("trips.parquet")).unwrap();
        let kinds: Vec<_> =
            parquet.columns.iter().map(|it| format!("{} {}", it.name, it.kind.word())).collect();
        assert_eq!(kinds, ["id number", "city text", "fare number", "at date"]);
        assert_eq!((parquet.row_count, parquet.left_out), (6000, 1));

        let mut rows = parquet.rows(&|_| true).unwrap();
        for id in 0..6000 {
            assert!(rows.next().unwrap());
            assert_eq!(rows.cell(0), Cell::Whole(id));
            let city = Cell::Text(format!("city {id}").into());
            assert_eq!(rows.cell(1), if id % 3 == 0 { Cell::Nothing } else { city });
            assert_eq!(rows.cell(2), Cell::Nothing);
        }
        assert_eq!(rows.cell(3), Cell::Text("1970-01-01 01:39:59".into()));
        assert!(!rows.next().unwrap());

        // Nothing is read for a question that only counts.
        let mut rows = parquet.rows(&|_| false).unwrap();
        let mut count = 0;
        while rows.next().unwrap() {
            count += 1;
        }
        assert_eq!((count, rows.cell(0)), (6000, Cell::Nothing));
    }
}

/// A broken file is an error, and never a program that stops.
#[test]
fn broken_files_are_errors() {
    let files = TestFiles::default();
    let path = files.path("trips.parquet");
    write(&path, Compression::SNAPPY);
    let good = std::fs::read(&path).unwrap();
    for place in (4..good.len()).step_by(good.len() / 300) {
        let mut bad = good.clone();
        bad[place] ^= 0x5a;
        std::fs::write(&path, &bad).unwrap();
        if let Ok(parquet) = Parquet::open(&path) {
            let mut rows = parquet.rows(&|_| true).unwrap();
            let mut count = 0;
            while let Ok(true) = rows.next() {
                count += 1;
                assert!(count <= 100_000, "rows without an end");
            }
        }
    }
    std::fs::write(&path, &good[..good.len() / 2]).unwrap();
    assert!(Parquet::open(&path).is_err());
}

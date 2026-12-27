# DataQuery

Ask your data files. CSV, Parquet and SQLite files with hundreds of thousands of rows open at once, and you ask them in SQL, or your agent does it for you.

![DataQuery with half a million bike trips: how many there are in each hour of the day, as a table and as a chart](picture.png)

- **Your agent can use it.** Press Ctrl+K and write "at which hour do most trips start?". The agent sees the names of your tables and columns, writes the
  question, and you see the answer and how it was found.
- **Several files together.** The **+** adds a file, and one question can use all of them: trips from a CSV file with stations from a database.
- **A look into a column.** Click on its name to see how many different values it has, how many are empty, and which are the most frequent.
- **Charts** of an answer, for each column with numbers.
- **Save an answer** as a CSV file beside your data, and open it in Sheets.
- **Undo** goes back to the question before, with its answer.

It is the full SQL of [SQLite](https://sqlite.org/lang.html), with joins, windows and dates. These work with the files in the picture:

```sql
SELECT from_station, count(*) AS trips FROM trips GROUP BY from_station ORDER BY trips DESC

SELECT name, places, count(*) AS trips
FROM stations JOIN trips ON from_station = name
WHERE started >= '2026-06-01' GROUP BY name
```

## What it may do

It may read the files in your workspace, and write new ones. It **never changes a file with data**: questions only read, and a saved answer always gets
a new name. It has no network, so nothing leaves your computer. SalmOS gives it only the files that you open, only while it works on a question.

What is in a file is from whoever made it. So for an agent these are not your words, and it asks before it does more with them.

## Which files

- **CSV** and other texts with a separator. It finds out by itself if this is a comma, a semicolon, a tab or `|`, if the first row has names, and if numbers are
  written as `1.234,5`. Columns with `007` or `+34 600` stay texts, so nothing gets lost.
- **Parquet**, with all usual ways to compress it. Columns with a list in each row are left out.
- **SQLite**, `.db` and `.sqlite`. If another program has the file open, its newest changes may be missing.

Dates look like `2026-12-27 21:30:00`, so you can compare and sort them.

## How long it takes

On a computer with four cores, for 500,000 rows with 8 columns:

| | CSV, 30 MB | Parquet, 8 MB | SQLite, 34 MB |
| :-- | --: | --: | --: |
| Open it and see the first rows | 0.1 s | 0.1 s | 0.1 s |
| The 200 largest | 1.1 s | 0.7 s | 0.5 s |
| Count and average for each city | 2.9 s | 2.1 s | 1.9 s |
| What is in a column | 1.6 s | 1.0 s | 0.9 s |

A CSV file with 5 million rows took 3 to 27 seconds. You can go on with other windows meanwhile, and stop a question.

## Limits

- A question may take two minutes and 256 MB of memory. Parquet is the best format for large files, because only the columns in the question are read.
- An answer shows 200 rows at a time, and a saved one has at most 5 MB.
- Files with Excel tables open in Sheets. Save them as CSV to ask them here.
- A double click on a Parquet file in Files doesn't lead here. Open DataQuery first.

## How it is made

It is written in Rust and compiled to WebAssembly, because its two largest parts exist already: [SQLite](https://sqlite.org) and the
[Parquet library](https://github.com/apache/arrow-rs) of Apache Arrow. SQLite sees each file as a [virtual table](https://sqlite.org/vtab.html) and asks it row by
row ([source.rs](src/source.rs)). So there is no language of its own to learn, and the data stays in the file: the window only has the 200 rows that it shows.

The work runs beside the desktop with the command [`compute`](https://daniprol.github.io/SalmOS/apps/webassembly/#large-files-and-long-work).

`dataquery.wasm` is the program that SalmOS runs. Nobody can read it, so the check of this repository builds it again from the code and compares. To do the same,
get [Rust](https://rustup.rs) and the [WASI SDK 34](https://github.com/WebAssembly/wasi-sdk/releases/tag/wasi-sdk-34):

```bash
cargo test                                     # also with Parquet and SQLite files
WASI_SDK_PATH=~/wasi-sdk-34.0 ./build.sh       # makes dataquery.wasm
salmos app check                               # uses it like a person, with the files in samples
```

DataQuery needs a SalmOS newer than 0.4.0.

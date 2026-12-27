//! Reads a Parquet file in parts: only the columns that a question is about, a few thousand rows at a time.

use parquet::basic::{ConvertedType, LogicalType, TimeUnit, Type};
use parquet::column::reader::{ColumnReader, ColumnReaderImpl};
use parquet::data_type::{ByteArray, DataType, FixedLenByteArray, Int96};
use parquet::file::reader::{FileReader, SerializedFileReader};
use parquet::schema::types::ColumnDescriptor;

use crate::file_parts::FileParts;
use crate::source::{Cell, Column, Kind, clean_name};
use crate::values::{self, Meaning};

/// How many rows are in memory at a time.
const BATCH: usize = 2048;
/// In `places`, for a row without a value.
const NOWHERE: u32 = u32::MAX;

/// What is in a Parquet file.
#[derive(Debug)]
pub struct Parquet {
    path: String,
    pub columns: Vec<Column>,
    /// Where each of `columns` is in the file, and what its values mean.
    leaves: Vec<(usize, Meaning)>,
    /// Columns with a list in each row have no place in a table.
    pub left_out: usize,
    pub row_count: i64,
}

impl Parquet {
    pub fn open(path: &str) -> Result<Parquet, String> {
        let reader = reader(path)?;
        let file = reader.metadata().file_metadata();
        let (mut columns, mut leaves, mut left_out) = (Vec::new(), Vec::new(), 0);
        for (index, leaf) in file.schema_descr().columns().iter().enumerate() {
            if leaf.max_rep_level() > 0 {
                left_out += 1;
                continue;
            }
            let meaning = meaning(leaf);
            let name = clean_name(&leaf.path().string(), index, &columns);
            columns.push(Column { name, kind: kind(leaf, meaning) });
            leaves.push((index, meaning));
        }
        if columns.is_empty() {
            return Err("there are no columns in this file that fit into a table".into());
        }
        let row_count = file.num_rows();
        Ok(Parquet { path: path.into(), columns, leaves, left_out, row_count })
    }

    pub fn rows(&self, is_used: &dyn Fn(usize) -> bool) -> Result<ParquetRows, String> {
        let reader = reader(&self.path)?;
        let loaded = self.leaves.iter().enumerate().map(|(column, (leaf, meaning))| {
            is_used(column).then(|| Loaded {
                leaf: *leaf,
                meaning: *meaning,
                reader: None,
                values: Values::None,
                places: Vec::new(),
            })
        });
        Ok(ParquetRows { columns: loaded.collect(), reader, group: 0, left: 0, count: 0, at: 0 })
    }
}

fn reader(path: &str) -> Result<SerializedFileReader<FileParts>, String> {
    let file = FileParts::open(path).map_err(|error| error.to_string())?;
    SerializedFileReader::new(file).map_err(|error| error.to_string())
}

/// Goes through the rows of a file.
pub struct ParquetRows {
    reader: SerializedFileReader<FileParts>,
    /// None for a column that nobody asks for.
    columns: Vec<Option<Loaded>>,
    /// The next group of rows in the file.
    group: usize,
    /// How many rows of the group are not loaded yet.
    left: usize,
    /// How many rows are loaded.
    count: usize,
    /// The row, among those that are loaded.
    at: usize,
}

impl ParquetRows {
    /// Goes to the next row. False after the last one.
    pub fn next(&mut self) -> Result<bool, String> {
        self.at += 1;
        while self.at >= self.count {
            if self.left == 0 {
                if self.group == self.reader.num_row_groups() {
                    return Ok(false);
                }
                self.open_group()?;
            }
            self.count = self.left.min(BATCH);
            self.left -= self.count;
            self.at = 0;
            for column in self.columns.iter_mut().flatten() {
                column.load(self.count)?;
            }
        }
        Ok(true)
    }

    fn open_group(&mut self) -> Result<(), String> {
        let group = self.reader.get_row_group(self.group).map_err(|error| error.to_string())?;
        self.left = usize::try_from(group.metadata().num_rows()).unwrap_or(0);
        for column in self.columns.iter_mut().flatten() {
            let reader = group.get_column_reader(column.leaf).map_err(|error| error.to_string())?;
            column.reader = Some(reader);
        }
        self.group += 1;
        Ok(())
    }

    pub fn cell(&self, column: usize) -> Cell<'_> {
        self.columns
            .get(column)
            .and_then(Option::as_ref)
            .map_or(Cell::Nothing, |it| it.cell(self.at))
    }
}

/// The values of one column that are in memory.
struct Loaded {
    leaf: usize,
    meaning: Meaning,
    reader: Option<ColumnReader>,
    values: Values,
    /// Where the value of each row is. Empty when every row has one.
    places: Vec<u32>,
}

enum Values {
    None,
    Truth(Vec<bool>),
    Int(Vec<i32>),
    Long(Vec<i64>),
    Moment(Vec<Int96>),
    Float(Vec<f32>),
    Double(Vec<f64>),
    Bytes(Vec<ByteArray>),
    Fixed(Vec<FixedLenByteArray>),
}

impl Loaded {
    fn load(&mut self, count: usize) -> Result<(), String> {
        let places = &mut self.places;
        self.values = match &mut self.reader {
            None => Values::None,
            Some(ColumnReader::BoolColumnReader(it)) => Values::Truth(read(it, count, places)?),
            Some(ColumnReader::Int32ColumnReader(it)) => Values::Int(read(it, count, places)?),
            Some(ColumnReader::Int64ColumnReader(it)) => Values::Long(read(it, count, places)?),
            Some(ColumnReader::Int96ColumnReader(it)) => Values::Moment(read(it, count, places)?),
            Some(ColumnReader::FloatColumnReader(it)) => Values::Float(read(it, count, places)?),
            Some(ColumnReader::DoubleColumnReader(it)) => Values::Double(read(it, count, places)?),
            Some(ColumnReader::ByteArrayColumnReader(it)) => {
                Values::Bytes(read(it, count, places)?)
            }
            Some(ColumnReader::FixedLenByteArrayColumnReader(it)) => {
                Values::Fixed(read(it, count, places)?)
            }
        };
        Ok(())
    }

    fn cell(&self, row: usize) -> Cell<'_> {
        let place = if self.places.is_empty() {
            row
        } else {
            match self.places.get(row) {
                None | Some(&NOWHERE) => return Cell::Nothing,
                Some(place) => *place as usize,
            }
        };
        let cell = match &self.values {
            Values::None => None,
            Values::Truth(all) => all.get(place).map(|it| Cell::Whole(i64::from(*it))),
            Values::Int(all) => {
                all.get(place).map(|it| values::whole(i64::from(*it), self.meaning))
            }
            Values::Long(all) => all.get(place).map(|it| values::whole(*it, self.meaning)),
            Values::Moment(all) => {
                all.get(place).map(|it| values::whole(it.to_millis(), Meaning::Moment(1000)))
            }
            Values::Float(all) => all.get(place).map(|it| values::real_of(*it)),
            Values::Double(all) => all.get(place).map(|it| Cell::Real(*it)),
            Values::Bytes(all) => all.get(place).map(|it| values::bytes(it.data(), self.meaning)),
            Values::Fixed(all) => all.get(place).map(|it| values::bytes(it.data(), self.meaning)),
        };
        cell.unwrap_or(Cell::Nothing)
    }
}

/// Reads `count` rows, and fills `places` when some of them have no value.
fn read<T: DataType>(
    reader: &mut ColumnReaderImpl<T>,
    count: usize,
    places: &mut Vec<u32>,
) -> Result<Vec<T::T>, String> {
    let (mut found, mut levels) = (Vec::with_capacity(count), Vec::new());
    let mut rows = 0;
    // One call can stop at the end of a page.
    while rows < count {
        let read = reader.read_records(count - rows, Some(&mut levels), None, &mut found);
        let (more, ..) = read.map_err(|error| error.to_string())?;
        if more == 0 {
            return Err("this file ends too early".into());
        }
        rows += more;
    }
    places.clear();
    if found.len() < count {
        let highest = levels.iter().copied().max().unwrap_or(0);
        let mut next = 0;
        places.extend(levels.iter().map(|level| {
            if found.is_empty() || *level < highest {
                return NOWHERE;
            }
            next += 1;
            next - 1
        }));
    }
    Ok(found)
}

/// What the values of a column stand for. Older files say it in another way.
fn meaning(leaf: &ColumnDescriptor) -> Meaning {
    let per_second = |unit: &TimeUnit| match unit {
        TimeUnit::MILLIS => 1_000,
        TimeUnit::MICROS => 1_000_000,
        TimeUnit::NANOS => 1_000_000_000,
    };
    match leaf.logical_type_ref() {
        Some(LogicalType::Date) => Meaning::Day,
        Some(LogicalType::Timestamp(it)) => Meaning::Moment(per_second(&it.unit)),
        Some(LogicalType::Time(it)) => Meaning::Time(per_second(&it.unit)),
        Some(LogicalType::Decimal(it)) => Meaning::Decimal(it.scale),
        Some(LogicalType::Integer(it)) if !it.is_signed => Meaning::Unsigned(it.bit_width),
        Some(LogicalType::Uuid) => Meaning::Uuid,
        Some(LogicalType::Float16) => Meaning::Half,
        Some(_) => Meaning::Plain,
        None => match leaf.converted_type() {
            ConvertedType::DATE => Meaning::Day,
            ConvertedType::TIMESTAMP_MILLIS => Meaning::Moment(1_000),
            ConvertedType::TIMESTAMP_MICROS => Meaning::Moment(1_000_000),
            ConvertedType::TIME_MILLIS => Meaning::Time(1_000),
            ConvertedType::TIME_MICROS => Meaning::Time(1_000_000),
            ConvertedType::DECIMAL => Meaning::Decimal(leaf.type_scale()),
            ConvertedType::UINT_32 => Meaning::Unsigned(32),
            ConvertedType::UINT_64 => Meaning::Unsigned(64),
            _ => Meaning::Plain,
        },
    }
}

fn kind(leaf: &ColumnDescriptor, meaning: Meaning) -> Kind {
    let is_text = matches!(
        leaf.logical_type_ref(),
        Some(LogicalType::String | LogicalType::Enum | LogicalType::Json)
    ) || matches!(
        leaf.converted_type(),
        ConvertedType::UTF8 | ConvertedType::ENUM | ConvertedType::JSON
    );
    match (meaning, leaf.physical_type()) {
        (Meaning::Day | Meaning::Moment(_), _) | (_, Type::INT96) => Kind::Date,
        (Meaning::Time(_) | Meaning::Uuid, _) => Kind::Text,
        (Meaning::Decimal(_) | Meaning::Half, _) => Kind::Number,
        (_, Type::BYTE_ARRAY | Type::FIXED_LEN_BYTE_ARRAY) if is_text => Kind::Text,
        (_, Type::BYTE_ARRAY | Type::FIXED_LEN_BYTE_ARRAY) => Kind::Data,
        _ => Kind::Number,
    }
}

#[cfg(test)]
#[path = "parquet_tests.rs"]
mod tests;

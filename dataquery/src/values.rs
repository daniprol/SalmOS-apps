//! Turns what a Parquet file stores into what a person reads, such as 20,814 days since 1970 into `2026-12-27`.

use std::borrow::Cow;

use crate::source::Cell;

const DAY: i64 = 86_400;

/// What a stored value stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Meaning {
    Plain,
    /// Never below zero, with this many bits.
    Unsigned(i8),
    /// Days since 1970.
    Day,
    /// Since 1970, in parts of a second: how many of them there are in one.
    Moment(i64),
    /// Since midnight, in the same way.
    Time(i64),
    /// How many of the digits are after the point.
    Decimal(i32),
    Uuid,
    /// A number in 16 bits.
    Half,
}

pub fn whole(value: i64, meaning: Meaning) -> Cell<'static> {
    match meaning {
        Meaning::Unsigned(64) if value < 0 => Cell::Real(value as u64 as f64),
        Meaning::Unsigned(32) => Cell::Whole(i64::from(value as u32)),
        Meaning::Day => Cell::Text(day(value).into()),
        Meaning::Moment(parts) => {
            let seconds = value.div_euclid(parts);
            let date = day(seconds.div_euclid(DAY));
            let time = time(seconds.rem_euclid(DAY), value.rem_euclid(parts), parts);
            Cell::Text(format!("{date} {time}").into())
        }
        Meaning::Time(parts) => {
            Cell::Text(time(value.div_euclid(parts), value.rem_euclid(parts), parts).into())
        }
        Meaning::Decimal(0) => Cell::Whole(value),
        Meaning::Decimal(scale) => Cell::Real(value as f64 / 10f64.powi(scale)),
        _ => Cell::Whole(value),
    }
}

/// `2026-12-27 21:30:00`, from the milliseconds since 1970.
pub fn clock(now_ms: i64) -> String {
    let seconds = now_ms.div_euclid(1000);
    format!("{} {}", day(seconds.div_euclid(DAY)), time(seconds.rem_euclid(DAY), 0, 1))
}

/// The number with the fewest digits that is the same in 32 bits: 0.1, and not 0.10000000149.
pub fn real_of(value: f32) -> Cell<'static> {
    Cell::Real(value.to_string().parse().unwrap_or(f64::from(value)))
}

pub fn bytes(bytes: &[u8], meaning: Meaning) -> Cell<'_> {
    match meaning {
        Meaning::Decimal(scale) => {
            // The highest byte is first, and its first bit is the sign.
            let start = if bytes.first().is_some_and(|first| *first >= 128) { -1.0 } else { 0.0 };
            let digits = bytes.iter().fold(start, |sum, byte| sum * 256.0 + f64::from(*byte));
            Cell::Real(digits / 10f64.powi(scale))
        }
        Meaning::Half if bytes.len() == 2 => {
            Cell::Real(half(u16::from_le_bytes([bytes[0], bytes[1]])))
        }
        Meaning::Uuid if bytes.len() == 16 => {
            let hex =
                |part: &[u8]| part.iter().map(|byte| format!("{byte:02x}")).collect::<String>();
            let parts = [&bytes[..4], &bytes[4..6], &bytes[6..8], &bytes[8..10], &bytes[10..]];
            Cell::Text(parts.map(hex).join("-").into())
        }
        _ => match std::str::from_utf8(bytes) {
            Ok(text) => Cell::Text(Cow::Borrowed(text)),
            Err(_) => Cell::Data(bytes),
        },
    }
}

fn half(bits: u16) -> f64 {
    let sign = if bits >> 15 == 1 { -1.0 } else { 1.0 };
    let (exponent, part) = (i32::from(bits >> 10 & 31), f64::from(bits & 1023) / 1024.0);
    sign * match exponent {
        0 => part * 2f64.powi(-14),
        31 if part == 0.0 => f64::INFINITY,
        31 => f64::NAN,
        _ => (1.0 + part) * 2f64.powi(exponent - 15),
    }
}

/// The date of a day, counted from 1970. From "chrono-Compatible Low-Level Date Algorithms" by Howard Hinnant.
fn day(days: i64) -> String {
    let days = days.saturating_add(719_468);
    let era = days.div_euclid(146_097);
    let of_era = days.rem_euclid(146_097);
    let year = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let month = (5 * of_year + 2) / 153;
    let day = of_year - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    let year = year + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// `21:30:00`, with the parts of the second only when there are some.
fn time(seconds: i64, part: i64, parts: i64) -> String {
    let clock = format!("{:02}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60);
    if part == 0 {
        return clock;
    }
    let width = parts.ilog10() as usize;
    format!("{clock}.{}", format!("{part:0width$}").trim_end_matches('0'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(cell: Cell) -> String {
        match cell {
            Cell::Text(text) => text.into_owned(),
            other => format!("{other:?}"),
        }
    }

    #[test]
    fn numbers_become_dates_and_times() {
        for (days, date) in
            [(0, "1970-01-01"), (-1, "1969-12-31"), (11_016, "2000-02-29"), (20_814, "2026-12-27")]
        {
            assert_eq!(text(whole(days, Meaning::Day)), date);
        }
        let moment = 1_798_329_600_250;
        assert_eq!(text(whole(moment, Meaning::Moment(1000))), "2026-12-27 00:00:00.25");
        assert_eq!(text(whole(-1, Meaning::Moment(1))), "1969-12-31 23:59:59");
        assert_eq!(text(whole(45_296_000_000, Meaning::Time(1_000_000))), "12:34:56");
        // No date of a broken file may stop the program.
        for value in [i64::MIN, i64::MAX] {
            whole(value, Meaning::Day);
            whole(value, Meaning::Moment(1));
        }
    }

    #[test]
    fn numbers_keep_their_value() {
        assert_eq!(whole(-1, Meaning::Unsigned(32)), Cell::Whole(4_294_967_295));
        assert_eq!(whole(-1, Meaning::Unsigned(64)), Cell::Real(u64::MAX as f64));
        assert_eq!(whole(1999, Meaning::Decimal(2)), Cell::Real(19.99));
        assert_eq!(bytes(&[0x07, 0xcf], Meaning::Decimal(2)), Cell::Real(19.99));
        assert_eq!(bytes(&[0xff, 0xff], Meaning::Decimal(2)), Cell::Real(-0.01));
        assert_eq!(bytes(&[0x00, 0x3e], Meaning::Half), Cell::Real(1.5));
        assert_eq!(real_of(0.1), Cell::Real(0.1));
        assert_eq!(bytes(&[0xff, 0x00], Meaning::Plain), Cell::Data(&[0xff, 0x00]));
    }
}

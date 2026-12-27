use crate::{Fault, Read};
use crate::cursor::Cursor;

/// What a text has that a reader should know, each at its first place.
#[derive(Default)]
pub struct Marks {
    /// A value that is no character or no date. Something else stands for it.
    pub repair: Option<Fault>,
    /// A character that is there as it is, and that XML 1.0 can't hold.
    pub control: Option<Fault>,
}

// XML 1.0 Char leaves out the C0 controls but tab, CR and LF, and FFFE, FFFF.
pub fn control(code: u32) -> bool {
    code == 0xfffe || code == 0xffff || (code < 32 && code != 9 && code != 10 && code != 13)
}

/// A name. It has only characters that XML can hold.
pub fn unicode(bytes: &[u8], at: usize) -> Read<String> {
    let mut marks = Marks::default();
    let text = utf16(bytes, at, &mut marks)?;
    match marks.repair.or(marks.control) {
        Some(fault) => Err(fault),
        None => Ok(text),
    }
}

// Scalar strings may have a final terminator. A character reference
// and a counted CDATA section have no terminator to strip.
fn string(bytes: &[u8], at: usize, marks: &mut Marks) -> Read<String> {
    utf16(bytes.strip_suffix(&[0, 0]).unwrap_or(bytes), at, marks)
}

/// U+FFFD stands for half of a surrogate pair, which no UTF-8 can carry.
pub fn utf16(bytes: &[u8], at: usize, marks: &mut Marks) -> Read<String> {
    if bytes.len() % 2 != 0 {
        return Err((at, "odd UTF-16 byte count"));
    }
    let mut text = String::with_capacity(bytes.len() / 2);
    let mut i = 0;
    while i < bytes.len() {
        let mut code = u16::from_le_bytes([bytes[i], bytes[i + 1]]) as u32;
        if (0xd800..=0xdbff).contains(&code) && i + 4 <= bytes.len() {
            let low = u16::from_le_bytes([bytes[i + 2], bytes[i + 3]]) as u32;
            if (0xdc00..=0xdfff).contains(&low) {
                code = 65536 + (code - 0xd800) * 1024 + low - 0xdc00;
                i += 2;
            }
        }
        if control(code) {
            marks.control.get_or_insert((at + i, "illegal XML character"));
        }
        match char::from_u32(code) {
            Some(ch) => text.push(ch),
            None => {
                marks.repair.get_or_insert((at + i, "unpaired surrogate"));
                text.push('\u{fffd}');
            }
        }
        i += 2;
    }
    Ok(text)
}

fn ansi(bytes: &[u8], at: usize, marks: &mut Marks) -> Read<String> {
    let high = [
        8364, 129, 8218, 402, 8222, 8230, 8224, 8225, 710, 8240, 352, 8249, 338, 141, 381, 143,
        144, 8216, 8217, 8220, 8221, 8226, 8211, 8212, 732, 8482, 353, 8250, 339, 157, 382, 376,
    ];
    let mut text = String::new();
    for (i, &b) in bytes.iter().enumerate() {
        if b == 0 && i + 1 == bytes.len() {
            break;
        }
        let code = if b >= 128 && b < 160 {
            high[b as usize - 128]
        } else {
            b as u32
        };
        if control(code) {
            marks.control.get_or_insert((at + i, "illegal XML character"));
        }
        // The log doesn't name the code page of the machine that wrote it.
        if b >= 128 {
            marks.repair.get_or_insert((at + i, "unknown ANSI code page"));
        }
        text.push(char::from_u32(code).ok_or((at + i, "bad ANSI byte"))?);
    }
    Ok(text)
}

/// The text of a value that breaks off at the end of the cursor.
pub fn torn(kind: u8, mut c: Cursor<'_>, marks: &mut Marks) -> Read<String> {
    let at = c.pos;
    if kind == 2 {
        ansi(c.take(c.left())?, at, marks)
    } else {
        utf16(c.take(c.left())?, at, marks)
    }
}

fn month_length(year: u64, month: u64) -> u64 {
    match month {
        2 => {
            if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) {
                29
            } else {
                28
            }
        }
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

// 1601 begins a Gregorian cycle. A cycle's last century and quadrennium
// each have a leap day that belongs to the preceding year.
pub fn filetime(ticks: u64) -> String {
    let seconds = ticks / 10000000;
    let days = seconds / 86400;
    let mut year = 1601 + days / 146097 * 400;
    let mut day = days % 146097;
    let centuries = (day / 36524).min(3);
    day -= centuries * 36524;
    year += centuries * 100 + day / 1461 * 4;
    day %= 1461;
    let years = (day / 365).min(3);
    day -= years * 365;
    year += years;

    let mut month = 1;
    while month < 12 && day >= month_length(year, month) {
        day -= month_length(year, month);
        month += 1;
    }
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:07}Z",
        year,
        month,
        day + 1,
        seconds / 3600 % 24,
        seconds / 60 % 60,
        seconds % 60,
        ticks % 10000000
    )
}

fn systemtime(c: &mut Cursor<'_>, marks: &mut Marks) -> Read<String> {
    let at = c.pos;
    let mut words = [0u16; 8];
    for word in &mut words {
        *word = c.short()?;
    }
    let [y, m, _, d, h, min, s, ms] = words;
    let (y, m, d) = (y as u64, m as u64, d as u64);
    if y == 0
        || m == 0
        || m > 12
        || d == 0
        || d > month_length(y, m)
        || h > 23
        || min > 59
        || s > 59
        || ms > 999
    {
        marks.repair.get_or_insert((at, "invalid SYSTEMTIME"));
        let mut text = String::from("[invalid SYSTEMTIME");
        for word in words {
            text.push_str(&format!(" {}", word));
        }
        text.push(']');
        return Ok(text);
    }
    Ok(format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}0000Z",
        y, m, d, h, min, s, ms
    ))
}

fn sid(c: &mut Cursor<'_>) -> Read<String> {
    let revision = c.byte()?;
    let count = c.byte()?;
    let mut authority = 0u64;
    for &b in c.take(6)? {
        authority = (authority << 8) | b as u64;
    }
    let mut text = format!("S-{}-{}", revision, authority);
    for _ in 0..count {
        text.push_str(&format!("-{}", c.word()?));
    }
    Ok(text)
}

pub fn width(kind: u8) -> Option<usize> {
    match kind {
        3 | 4 => Some(1),
        5 | 6 => Some(2),
        7 | 8 | 11 | 13 | 20 => Some(4),
        9 | 10 | 12 | 17 | 21 => Some(8),
        15 | 18 => Some(16),
        _ => None,
    }
}

pub fn scalar(kind: u8, mut c: Cursor<'_>, marks: &mut Marks) -> Read<String> {
    let start = c.pos;
    let size = c.left();
    let text = match kind {
        0 => return Ok(String::new()),
        1 | 35 => string(c.take(size)?, start, marks)?,
        2 => ansi(c.take(size)?, start, marks)?,
        3 => (c.byte()? as i8).to_string(),
        4 => c.byte()?.to_string(),
        5 => (c.short()? as i16).to_string(),
        6 => c.short()?.to_string(),
        7 => (c.word()? as i32).to_string(),
        8 => c.word()?.to_string(),
        9 => (c.wide()? as i64).to_string(),
        10 => c.wide()?.to_string(),
        11 => f32::from_bits(c.word()?).to_string(),
        12 => f64::from_bits(c.wide()?).to_string(),
        // As in omerbenamram/evtx 0.18.0 value_variant.rs, keep
        // irregular boolean words. Some providers store bit masks.
        13 => match c.word()? {
            0 => "false".to_string(),
            1 => "true".to_string(),
            n => (n as i32).to_string(),
        },
        14 => {
            let digits = b"0123456789ABCDEF";
            let mut hex = String::with_capacity(size * 2);
            for &b in c.take(size)? {
                hex.push(digits[(b >> 4) as usize] as char);
                hex.push(digits[(b & 15) as usize] as char);
            }
            hex
        }
        15 => {
            let a = c.word()?;
            let b = c.short()?;
            let d = c.short()?;
            let e = c.take(8)?;
            format!(
                "{{{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}}}",
                a, b, d, e[0], e[1], e[2], e[3], e[4], e[5], e[6], e[7]
            )
        }
        16 | 32 => match size {
            4 => format!("0x{:x}", c.word()?),
            8 => format!("0x{:x}", c.wide()?),
            _ => return Err((start, "invalid pointer width")),
        },
        17 => filetime(c.wide()?),
        18 => systemtime(&mut c, marks)?,
        19 => sid(&mut c)?,
        20 => format!("0x{:x}", c.word()?),
        21 => format!("0x{:x}", c.wide()?),
        _ => return Err((start, "unknown value type")),
    };
    if c.left() != 0 {
        return Err((c.pos, "wrong scalar width"));
    }
    Ok(text)
}

#[test]
fn tick_precision() {
    assert_eq!(filetime(116444736000000001), "1970-01-01T00:00:00.0000001Z");
    assert_eq!(filetime(125962560000000000), "2000-02-29T00:00:00.0000000Z");
}

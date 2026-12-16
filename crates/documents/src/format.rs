//! Shows a number the way Excel does: "€1,250.00", "12%", "14 Dec 2026". Excel takes the signs for thousands and decimals,
//! and the short date, from the settings of Windows. We always write 1,250.00 and 2026-12-14.

/// The formats that Excel knows by number only.
pub fn built_in(id: u32) -> &'static str {
    match id {
        1 => "0",
        2 => "0.00",
        3 => "#,##0",
        4 => "#,##0.00",
        5 | 6 => "$#,##0;-$#,##0",
        7 | 8 => "$#,##0.00;-$#,##0.00",
        9 => "0%",
        10 => "0.00%",
        11 => "0.00E+00",
        12 => "# ?/?",
        13 => "# ??/??",
        14 | 27..=31 | 34..=36 | 50..=58 => "yyyy-mm-dd",
        15 => "d-mmm-yy",
        16 => "d-mmm",
        17 => "mmm-yy",
        18 => "h:mm AM/PM",
        19 => "h:mm:ss AM/PM",
        20 | 32 => "h:mm",
        21 | 33 => "h:mm:ss",
        22 => "yyyy-mm-dd h:mm",
        37 | 38 => "#,##0;-#,##0",
        39 | 40 => "#,##0.00;-#,##0.00",
        41 | 42 => "#,##0;-#,##0;-",
        43 | 44 => "#,##0.00;-#,##0.00;-",
        45 => "mm:ss",
        46 => "[h]:mm:ss",
        47 => "mm:ss.0",
        48 => "##0.0E+0",
        49 => "@",
        _ => "General",
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Part {
    Text(String),
    /// White space as wide as some letter.
    Gap,
    /// `0`, `#` or `?`.
    Digit(char),
    Dot,
    Comma,
    Percent,
    Slash,
    /// The sign after the E.
    Exp(char),
    /// A letter of y, m, d, h, s, with how many there are.
    Date(char, usize),
    /// Hours, minutes or seconds that go on after 24 or 60.
    Total(char, usize),
    HalfDay(bool),
    General,
    /// The text of a cell.
    Whole,
}

#[derive(Default)]
struct Section {
    parts: Vec<Part>,
    when: Option<(String, f64)>,
}

/// A format that was read, because thousands of cells use the same one.
pub struct Format {
    /// At least one.
    sections: Vec<Section>,
    /// No format at all, which most cells have.
    general: bool,
}

impl Format {
    pub fn new(code: &str) -> Format {
        // Excel allows 255 letters
        let code: String = code.chars().take(255).collect();
        Format {
            sections: sections(&code),
            general: code.is_empty() || code.eq_ignore_ascii_case("general"),
        }
    }

    /// `from_1904`: some files of old Macs count days from there.
    pub fn number(&self, x: f64, from_1904: bool) -> String {
        if self.general {
            return general(x);
        }
        let all = &self.sections;
        let (mut section, mut minus) = (&all[0], x < 0.0);
        if all.iter().any(|s| s.when.is_some()) {
            let fits = |s: &&Section| match &s.when {
                None => true,
                Some((sign, n)) => match sign.as_str() {
                    "<" => x < *n,
                    "<=" => x <= *n,
                    ">" => x > *n,
                    ">=" => x >= *n,
                    "=" => x == *n,
                    _ => x != *n,
                },
            };
            section = all.iter().find(fits).unwrap_or(section);
        } else if x < 0.0 && all.len() > 1 {
            // A format of its own for less than zero writes its own minus
            (section, minus) = (&all[1], false);
        } else if x == 0.0 && all.len() > 2 {
            section = &all[2];
        }
        let parts = &section.parts;
        let has = |f: fn(&Part) -> bool| parts.iter().any(f);
        if has(|p| matches!(p, Part::Date(..) | Part::Total(..) | Part::HalfDay(_))) {
            return date(parts, x, from_1904);
        }
        let x = x.abs();
        let body = if has(|p| *p == Part::Slash) && has(|p| matches!(p, Part::Digit(_))) {
            fraction(parts, x)
        } else {
            plain(parts, x)
        };
        // -0.001 as 0.00 has no minus
        let zero = !body.contains(|c: char| ('1'..='9').contains(&c));
        let body = body.trim();
        if minus && !zero {
            format!("-{body}")
        } else {
            body.to_string()
        }
    }

    /// Text can have a format too, such as `"Dear "@`.
    pub fn text(&self, t: &str) -> String {
        // A cell holds 32,767 letters. With more, a format that repeats the text could fill the memory
        let with = |s: &&Section| s.parts.contains(&Part::Whole);
        let Some(s) = self
            .sections
            .iter()
            .find(with)
            .filter(|_| t.len() < 1 << 17)
        else {
            return t.to_string();
        };
        let part = |p: &Part| match p {
            Part::Text(s) => s.clone(),
            Part::Whole => t.to_string(),
            _ => String::new(),
        };
        s.parts.iter().map(part).collect()
    }
}

/// Cuts a format in its parts. There is always at least one section.
fn sections(code: &str) -> Vec<Section> {
    let mut all = vec![Section::default()];
    let mut c = code.chars().peekable();
    while let Some(ch) = c.next() {
        let same = |c: &mut std::iter::Peekable<std::str::Chars>| {
            let mut n = 1;
            while c.next_if(|n| n.eq_ignore_ascii_case(&ch)).is_some() {
                n += 1;
            }
            n
        };
        let part = match ch {
            ';' => {
                all.push(Section::default());
                continue;
            }
            '"' => Part::Text(c.by_ref().take_while(|&c| c != '"').collect()),
            '\\' => Part::Text(c.next().into_iter().collect()),
            '_' => {
                c.next();
                Part::Gap
            }
            // Fills the cell with the next letter
            '*' => {
                c.next();
                continue;
            }
            '[' => {
                let inside: String = c.by_ref().take_while(|&c| c != ']').collect();
                let low = inside.to_ascii_lowercase();
                let first = low.chars().next().unwrap_or(' ');
                if let Some(money) = inside.strip_prefix('$') {
                    let sign = money.split('-').next().unwrap_or("");
                    Part::Text(sign.to_string())
                } else if "hms".contains(first) && low.chars().all(|l| l == first) {
                    Part::Total(first, low.len())
                } else {
                    let sign = inside.trim_end_matches(|c: char| !"<>=".contains(c));
                    if let (false, Ok(n)) = (sign.is_empty(), inside[sign.len()..].parse())
                        && let Some(s) = all.last_mut()
                    {
                        s.when = Some((sign.to_string(), n));
                    }
                    // Otherwise a colour
                    continue;
                }
            }
            '0' | '#' | '?' => Part::Digit(ch),
            '.' => Part::Dot,
            ',' => Part::Comma,
            '%' => Part::Percent,
            '/' => Part::Slash,
            '@' => Part::Whole,
            'E' | 'e' if matches!(c.peek(), Some('+' | '-')) => Part::Exp(c.next().unwrap_or('+')),
            'y' | 'Y' | 'm' | 'M' | 'd' | 'D' | 'h' | 'H' | 's' | 'S' => {
                Part::Date(ch.to_ascii_lowercase(), same(&mut c))
            }
            'A' | 'a' => {
                let rest: String = c.clone().take(4).collect();
                let rest = rest.to_ascii_lowercase();
                let long = rest == "m/pm";
                if long || rest.starts_with("/p") {
                    c.nth(if long { 3 } else { 1 });
                    Part::HalfDay(long)
                } else {
                    Part::Text(ch.into())
                }
            }
            'G' | 'g' => {
                let rest: String = c.clone().take(6).collect();
                if rest.eq_ignore_ascii_case("eneral") {
                    c.nth(5);
                    Part::General
                } else {
                    Part::Text(ch.into())
                }
            }
            _ => Part::Text(ch.into()),
        };
        if let Some(s) = all.last_mut() {
            s.parts.push(part);
        }
    }
    if code.is_empty() {
        all[0].parts.push(Part::General);
    }
    all
}

/// The digits before and after the dot, rounded at 5 as people do. Excel knows 15 digits, so 1.005 is 1.005 and not the
/// 1.00499999999999989 that the computer makes of it.
fn digits(x: f64, places: usize) -> (String, String) {
    let sci = format!("{x:.14e}");
    let (mantissa, exp) = sci.split_once('e').unwrap_or(("0", "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let mut d: Vec<u8> = mantissa.bytes().filter(u8::is_ascii_digit).collect();
    // Digits that stay: those before the dot and `places` after it
    let keep = exp + 1 + places as i32;
    let up = keep >= 0 && d.get(keep as usize).is_some_and(|&n| n >= b'5');
    d.resize(keep.max(0) as usize, b'0');
    if up {
        let nines = d.iter().rev().take_while(|&&n| n == b'9').count();
        let at = d.len() - nines;
        d[at..].fill(b'0');
        if at == 0 {
            d.insert(0, b'1');
        } else {
            d[at - 1] += 1;
        }
    }
    let mut s: String = d.into_iter().map(char::from).collect();
    while s.len() < places + 1 {
        s.insert_str(0, &"0".repeat(places + 1 - s.len()));
    }
    let after = s.split_off(s.len() - places);
    let before = s.trim_start_matches('0');
    (before.to_string(), after)
}

/// What a cell without a format shows.
pub fn general(x: f64) -> String {
    let a = x.abs();
    let minus = if x < 0.0 { "-" } else { "" };
    if a == 0.0 {
        return "0".into();
    }
    if !(1e-9..1e11).contains(&a) {
        let s = plain(&sections("0.00000E+00")[0].parts, a);
        let (n, e) = s.split_once('E').unwrap_or((&s, "+00"));
        let n = n.trim_end_matches('0').trim_end_matches('.');
        return format!("{minus}{n}E{e}");
    }
    // Excel fits it in 11 places, with the dot
    let long = (a.log10().floor().max(0.0) as usize) + 1;
    let (before, after) = digits(a, 10usize.saturating_sub(long));
    let before = if before.is_empty() { "0" } else { &before };
    let after = after.trim_end_matches('0');
    let dot = if after.is_empty() { "" } else { "." };
    format!("{minus}{before}{dot}{after}")
}

fn plain(parts: &[Part], mut x: f64) -> String {
    let dot = parts.iter().position(|p| *p == Part::Dot);
    let exp = parts.iter().position(|p| matches!(p, Part::Exp(_)));
    let is_digit = |p: &Part| matches!(p, Part::Digit(_));
    let end = exp.unwrap_or(parts.len());
    let dot = dot.filter(|&d| d < end).unwrap_or(end);
    let places = parts[dot..end].iter().filter(|p| is_digit(p)).count();
    let first = parts.iter().position(is_digit);
    let last = parts[..dot].iter().rposition(is_digit);
    // Between digits a comma splits thousands, after them it divides by a thousand
    let mut group = false;
    for (i, p) in parts[..end].iter().enumerate() {
        match p {
            Part::Percent => x *= 100.0,
            Part::Comma if first.is_some_and(|f| i > f) => {
                if last.is_some_and(|l| i < l) {
                    group = true;
                } else {
                    x /= 1000.0;
                }
            }
            _ => {}
        }
    }
    let mut power = 0;
    if exp.is_some() && x > 0.0 {
        let step = parts[..dot].iter().filter(|p| is_digit(p)).count().max(1) as i32;
        power = (x.log10().floor() as i32).div_euclid(step) * step;
        let (big, _) = digits(x / 10f64.powi(power), places);
        // 9.99 can round to 10.0
        if big.len() as i32 > step {
            power += step;
        }
        x /= 10f64.powi(power);
    }
    let (before, after) = digits(x, places);
    let mut left: Vec<char> = before.chars().collect();
    // Before the dot from right to left, because the last digit sits in the last place
    let mut head = Vec::new();
    let mut done = 0;
    for (i, p) in parts[..dot].iter().enumerate().rev() {
        match p {
            Part::Digit(kind) => loop {
                let c = left.pop().or(match kind {
                    '0' => Some('0'),
                    '?' => Some(' '),
                    _ => None,
                });
                if let Some(c) = c {
                    if group && done > 0 && done % 3 == 0 && c != ' ' {
                        head.push(",".into());
                    }
                    head.push(c.to_string());
                    done += 1;
                }
                // The first place takes all digits that are left
                if first != Some(i) || left.is_empty() {
                    break;
                }
            },
            p => head.extend(sign(p, x)),
        }
    }
    if first.is_none_or(|f| f >= dot) {
        // Such as ".00"
        head.insert(0, left.iter().collect());
    }
    let mut s: String = head.into_iter().rev().collect();
    if first.is_none() {
        // Only words, such as "none", or the number without a format
        return parts.iter().filter_map(|p| sign(p, x)).collect();
    }
    // A # at the end only shows up when there is something to show
    let mut rest = after.chars();
    let mut tail = String::new();
    for p in &parts[dot..end] {
        match p {
            Part::Dot => tail.push('.'),
            Part::Digit(kind) => {
                let c = rest.next().unwrap_or('0');
                let nothing = c == '0' && rest.as_str().bytes().all(|b| b == b'0');
                match kind {
                    '#' if nothing => {}
                    '?' if nothing => tail.push(' '),
                    _ => tail.push(c),
                }
            }
            p => tail.extend(sign(p, x)),
        }
    }
    s.push_str(&tail);
    if let Some(e) = exp {
        let Part::Exp(how) = parts[e] else { return s };
        let width = parts[e..].iter().filter(|p| is_digit(p)).count();
        s.push('E');
        if power < 0 {
            s.push('-');
        } else if how == '+' {
            s.push('+');
        }
        s.push_str(&format!("{:0width$}", power.abs()));
        s.extend(parts[e..].iter().filter_map(|p| sign(p, x)));
    }
    s
}

fn sign(p: &Part, x: f64) -> Option<String> {
    match p {
        Part::Text(t) => Some(t.clone()),
        Part::Gap => Some(" ".into()),
        Part::Percent => Some("%".into()),
        Part::Slash => Some("/".into()),
        Part::General => Some(general(x)),
        _ => None,
    }
}

/// `# ?/?` and `# ?/8`.
fn fraction(parts: &[Part], x: f64) -> String {
    let slash = parts.iter().position(|p| *p == Part::Slash).unwrap_or(0);
    let count = |parts: &[Part]| {
        let digits = parts.iter().filter(|p| matches!(p, Part::Digit(_)));
        digits.count()
    };
    let fixed: String = parts[slash + 1..]
        .iter()
        .map_while(|p| match p {
            Part::Text(t) if t.len() == 1 && t.as_bytes()[0].is_ascii_digit() => Some(t.as_str()),
            Part::Digit('0') => Some("0"),
            _ => None,
        })
        .collect();
    // Is there a place for whole numbers before the one right in front of the slash?
    let whole = parts[..slash]
        .iter()
        .rposition(|p| matches!(p, Part::Text(t) if t == " "))
        .is_some_and(|gap| count(&parts[..gap]) > 0);
    let (big, rest) = if whole {
        (x.floor(), x.fract())
    } else {
        (0.0, x)
    };
    let near = |d: u32| ((rest * f64::from(d)).round(), d);
    let (top, under) = match fixed.parse::<u32>() {
        Ok(d) if d > 0 => near(d),
        _ => {
            let max = 10u32.pow(count(&parts[slash..]).clamp(1, 3) as u32);
            let off = |(n, d): (f64, u32)| (rest - n / f64::from(d)).abs();
            let mut best = near(1);
            for d in 2..max {
                if off(near(d)) < off(best) - 1e-12 {
                    best = near(d);
                }
            }
            best
        }
    };
    let (big, top) = if whole && top >= f64::from(under) {
        (big + 1.0, 0.0)
    } else {
        (big, top)
    };
    match (big, top) {
        (b, 0.0) => format!("{b}"),
        (0.0, t) => format!("{t}/{under}"),
        (b, t) => format!("{b} {t}/{under}"),
    }
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const DAYS: [&str; 7] = [
    "Saturday",
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
];

fn date(parts: &[Part], x: f64, from_1904: bool) -> String {
    let x = if from_1904 { x + 1462.0 } else { x };
    // Excel shows this too, for days before 1900 and after 9999
    if !(0.0..2_958_466.0).contains(&x) {
        return "########".into();
    }
    // Digits of a second that are shown: "ss.00"
    let small = parts
        .iter()
        .skip_while(|p| !matches!(p, Part::Date('s', _) | Part::Total('s', _)))
        .skip(1)
        .skip_while(|p| **p == Part::Dot)
        .take_while(|p| matches!(p, Part::Digit('0')))
        .count()
        .min(3);
    let unit = 10u64.pow(small as u32);
    let ticks = (x * 86400.0 * unit as f64).round() as u64;
    let (secs, part) = (ticks / unit, ticks % unit);
    let (day, time) = (secs / 86400, secs % 86400);
    let (year, month, dom) = civil(day);
    let (hour, minute, second) = (time / 3600, time / 60 % 60, time % 60);
    let half = parts.iter().any(|p| matches!(p, Part::HalfDay(_)));
    let two = |n: u64, long: usize| format!("{n:0w$}", w = long.min(2));
    let mut s = String::new();
    let mut last = ' ';
    for (i, p) in parts.iter().enumerate() {
        // An m next to hours or seconds is a minute
        let mut next = parts[i + 1..].iter().filter_map(|p| match p {
            Part::Date(c, _) | Part::Total(c, _) => Some(*c),
            _ => None,
        });
        match p {
            Part::Date('m', n) if *n <= 2 && (last == 'h' || next.next() == Some('s')) => {
                s.push_str(&two(minute, *n));
            }
            Part::Date(c, n) => {
                let name = |names: &[&str], i: usize| names[i % names.len()].to_string();
                let text = match (c, n) {
                    ('y', 1 | 2) => format!("{:02}", year % 100),
                    ('y', _) => year.to_string(),
                    ('m', 1 | 2) => two(month, *n),
                    ('m', 3) => name(&MONTHS, month as usize - 1)[..3].into(),
                    ('m', 5) => name(&MONTHS, month as usize - 1)[..1].into(),
                    ('m', _) => name(&MONTHS, month as usize - 1),
                    ('d', 1 | 2) => two(dom, *n),
                    ('d', 3) => name(&DAYS, day as usize)[..3].into(),
                    ('d', _) => name(&DAYS, day as usize),
                    ('h', _) if half => two((hour + 11) % 12 + 1, *n),
                    ('h', _) => two(hour, *n),
                    _ => two(second, *n),
                };
                s.push_str(&text);
            }
            Part::Total(c, n) => {
                let all = match c {
                    'h' => secs / 3600,
                    'm' => secs / 60,
                    _ => secs,
                };
                s.push_str(&format!("{all:0n$}"));
            }
            Part::HalfDay(long) => {
                let all = if hour < 12 { "AM" } else { "PM" };
                s.push_str(if *long { all } else { &all[..1] });
            }
            Part::Text(t) => s.push_str(t),
            Part::Slash => s.push('/'),
            Part::Comma => s.push(','),
            Part::Dot => s.push('.'),
            _ => {}
        }
        if let Part::Date(c, _) | Part::Total(c, _) = p {
            last = *c;
        }
        if small > 0 && *p == Part::Dot && last == 's' {
            s.push_str(&format!("{part:0small$}"));
        }
    }
    s.trim().to_string()
}

/// Excel believes that 1900 had a 29 February: day 60. Day 0 is "January 0".
fn civil(day: u64) -> (u64, u64, u64) {
    match day {
        0 => return (1900, 1, 0),
        60 => return (1900, 2, 29),
        _ => {}
    }
    // Days from 1 March of the year 0, so a leap day comes last
    let z = day + 693_899 + u64::from(day < 60);
    let era = z / 146_097;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (
        doy - (153 * mp + 2) / 5 + 1,
        if mp < 10 { mp + 3 } else { mp - 9 },
    );
    (yoe + era * 400 + u64::from(m <= 2), m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_numbers_like_excel() {
        for (code, x, want) in [
            ("General", 0.1 + 0.2, "0.3"),
            ("General", 1.0 / 3.0, "0.333333333"),
            ("General", -1234567.891, "-1234567.891"),
            ("General", 123456789012.0, "1.23457E+11"),
            ("General", 1e11, "1E+11"),
            ("General", 99999999999.0, "99999999999"),
            ("General", 0.0000000001, "1E-10"),
            ("0.00", 1.005, "1.01"),
            ("0.00", 2.675, "2.68"),
            ("0.00", -0.001, "0.00"),
            ("0", 0.5, "1"),
            ("0", 99.5, "100"),
            ("#,##0", 1234567.0, "1,234,567"),
            ("#,##0", 0.0, "0"),
            ("#,##0", -880.0, "-880"),
            ("#", 0.0, ""),
            ("000", 7.0, "007"),
            ("0.0#", 1.5, "1.5"),
            ("0.0#", 1.25, "1.25"),
            ("[$€-2] #,##0.00", 1250.0, "€ 1,250.00"),
            ("\"€\"#,##0;[Red]-\"€\"#,##0", -4800.0, "-€4,800"),
            ("#,##0.00 [$€-413]", 47.25, "47.25 €"),
            (
                "_(* #,##0.00_);_(* \\(#,##0.00\\);_(* \"-\"??_);_(@_)",
                -5.0,
                "(5.00)",
            ),
            (
                "_(* #,##0.00_);_(* \\(#,##0.00\\);_(* \"-\"??_);_(@_)",
                0.0,
                "-",
            ),
            ("0%", 0.05, "5%"),
            ("0.0%", 0.12345, "12.3%"),
            ("0.00E+00", 12345.0, "1.23E+04"),
            ("0.00E+00", 0.000999999, "1.00E-03"),
            ("##0.0E+0", 12345.0, "12.3E+3"),
            ("#,##0,", 1234567.0, "1,235"),
            ("0.0,,\" million\"", 1234567.0, "1.2 million"),
            ("000-0000", 5551234.0, "555-1234"),
            ("# ?/?", 1.5, "1 1/2"),
            ("# ?/8", 0.25, "2/8"),
            ("[<1]0.00;0", 0.5, "0.50"),
            ("[<1]0.00;0", 12.5, "13"),
            ("0 \"hours\"", 12.0, "12 hours"),
            ("\"none\"", 12.0, "none"),
            ("yyyy-mm-dd", 46370.0, "2026-12-14"),
            ("d mmmm yyyy", 46370.0, "14 December 2026"),
            ("ddd d mmm yy", 46370.0, "Mon 14 Dec 26"),
            ("d/m/yyyy", 61.0, "1/3/1900"),
            ("d/m/yyyy", 60.0, "29/2/1900"),
            ("d/m/yyyy", 59.0, "28/2/1900"),
            ("d/m/yyyy", 1.0, "1/1/1900"),
            ("h:mm", 0.5, "12:00"),
            ("h:mm AM/PM", 0.0, "12:00 AM"),
            ("hh:mm:ss", 0.999999, "00:00:00"),
            ("mm:ss.0", 0.00001157407 * 61.5, "01:01.5"),
            ("[h]:mm", 1.75, "42:00"),
            ("yyyy-mm-dd h:mm", 46370.604166, "2026-12-14 14:30"),
            ("d-m-yyyy", -1.0, "########"),
        ] {
            assert_eq!(Format::new(code).number(x, false), want, "{code} of {x}");
        }
        assert_eq!(Format::new("yyyy-mm-dd").number(0.0, true), "1904-01-01");
        assert_eq!(Format::new("\"Dear \"@").text("Karin"), "Dear Karin");
        assert_eq!(Format::new("0;-0;;_-@_-").text("Karin"), "Karin");
    }

    #[test]
    fn strange_formats_never_crash() {
        let signs: Vec<char> = "0#?.,%/@E+-ymdhs[]\"\\_*;$GA <>=€".chars().collect();
        let mut n = 7u64;
        for _ in 0..20_000 {
            let mut code = String::new();
            for _ in 0..12 {
                n = n
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                code.push(signs[(n >> 33) as usize % signs.len()]);
            }
            for x in [0.0, -1.5, 46370.3, 1e300, 1e-300, 5e-324, f64::MAX] {
                Format::new(&code).number(x, false);
            }
        }
        Format::new(&"0".repeat(1000)).number(1e308, false);
        Format::new(&format!("0.{}", "0".repeat(1000))).number(1e-308, false);
    }
}

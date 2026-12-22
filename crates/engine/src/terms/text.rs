//! What a terminal shows, as plain text: its output, drawn on a small screen of letters without colours. So a line that a
//! program wrote over and over is there once, and what the user wiped is gone.

/// More lines than anybody looks back. The oldest go first.
const LINES: usize = 4000;

#[derive(Default, Clone)]
struct Row {
    text: Vec<char>,
    /// It goes on in the next one: the terminal was too narrow, nobody pressed Enter.
    on: bool,
}

struct Screen {
    rows: Vec<Row>,
    /// The first row that is on the screen.
    top: usize,
    at: (usize, usize),
    size: (usize, usize),
    /// The screen of before, while a program such as an editor fills it.
    under: Option<(Vec<Row>, usize, (usize, usize))>,
}

impl Screen {
    fn row(&mut self) -> &mut Row {
        while self.rows.len() <= self.at.0 {
            self.rows.push(Row::default());
        }
        &mut self.rows[self.at.0]
    }

    fn down(&mut self) {
        self.at.0 += 1;
        if self.at.0 - self.top >= self.size.1 {
            self.top = self.at.0 + 1 - self.size.1;
        }
        self.row();
        if self.rows.len() > 2 * LINES && self.top > LINES {
            self.rows.drain(..LINES);
            (self.top, self.at.0) = (self.top - LINES, self.at.0 - LINES);
        }
    }

    fn put(&mut self, c: char) {
        if self.at.1 >= self.size.0 {
            self.row().on = true;
            self.at.1 = 0;
            self.down();
        }
        let col = self.at.1;
        let row = self.row();
        while row.text.len() <= col {
            row.text.push(' ');
        }
        row.text[col] = c;
        self.at.1 += 1;
    }

    fn go(&mut self, row: usize, col: usize) {
        self.at = (
            self.top + row.min(self.size.1 - 1),
            col.min(self.size.0 - 1),
        );
        self.row();
    }

    fn sequence(&mut self, text: &str, last: char) {
        let numbers: Vec<usize> = text
            .trim_start_matches(['?', '>', '='])
            .split(';')
            .map(|n| n.parse().unwrap_or(0).min(10_000))
            .collect();
        let first = numbers.first().copied().unwrap_or(0);
        let many = first.max(1);
        let (row, col) = (self.at.0 - self.top, self.at.1);
        match last {
            'A' => self.go(row.saturating_sub(many), col),
            'B' => self.go(row + many, col),
            'C' => self.go(row, col + many),
            'D' => self.go(row, col.saturating_sub(many)),
            'E' => self.go(row + many, 0),
            'F' => self.go(row.saturating_sub(many), 0),
            'G' | '`' => self.go(row, many - 1),
            'd' => self.go(many - 1, col),
            'H' | 'f' => {
                let col = numbers.get(1).copied().unwrap_or(0).max(1);
                self.go(many - 1, col - 1);
            }
            'J' if first == 3 => {
                self.rows.drain(..self.top.min(self.rows.len()));
                (self.at.0, self.top) = (self.at.0 - self.top, 0);
            }
            'J' => {
                let (from, to) = match first {
                    0 => (self.at.0 + 1, self.rows.len()),
                    1 => (self.top, self.at.0),
                    _ => (self.top, self.rows.len()),
                };
                for r in self.rows.iter_mut().take(to).skip(from) {
                    *r = Row::default();
                }
                if first < 2 {
                    self.wipe(first, col);
                }
            }
            'K' => self.wipe(first, col),
            'X' => {
                let row = self.row();
                let to = (col + many).min(row.text.len());
                (col..to).for_each(|i| row.text[i] = ' ');
            }
            'P' => {
                let row = self.row();
                let to = (col + many).min(row.text.len());
                if col < to {
                    row.text.drain(col..to);
                }
            }
            '@' => {
                let most = self.size.0;
                let row = self.row();
                if col < row.text.len() {
                    row.text.splice(col..col, vec![' '; many.min(most)]);
                    row.text.truncate(most);
                }
            }
            'h' | 'l' if text.starts_with('?') && matches!(first, 47 | 1047 | 1049) => {
                if last == 'h' && self.under.is_none() {
                    let rows = std::mem::take(&mut self.rows);
                    self.under = Some((rows, self.top, self.at));
                    (self.top, self.at) = (0, (0, 0));
                } else if last == 'l'
                    && let Some((rows, top, at)) = self.under.take()
                {
                    (self.rows, self.top, self.at) = (rows, top, at);
                }
                self.row();
            }
            _ => {}
        }
    }

    /// 0: from here, 1: up to here, 2: all of the line.
    fn wipe(&mut self, what: usize, col: usize) {
        let row = self.row();
        match what {
            0 => {
                row.text.truncate(col);
                row.on = false;
            }
            1 => {
                let to = (col + 1).min(row.text.len());
                (0..to).for_each(|i| row.text[i] = ' ');
            }
            _ => *row = Row::default(),
        }
    }
}

/// `size`: how wide and high the terminal is.
pub fn plain(output: &str, size: (u16, u16)) -> String {
    let mut s = Screen {
        rows: vec![Row::default()],
        top: 0,
        at: (0, 0),
        size: (size.0.max(1).into(), size.1.max(1).into()),
        under: None,
    };
    let mut all = output.chars();
    while let Some(c) = all.next() {
        match c {
            '\u{1b}' => match all.next() {
                Some('[') => {
                    let mut text = String::new();
                    for c in all.by_ref() {
                        if ('@'..='~').contains(&c) {
                            s.sequence(&text, c);
                            break;
                        }
                        text.push(c);
                    }
                }
                // A title, a link or another text for the terminal itself. It ends with a bell, or with an escape and a `\`.
                Some(']' | 'P' | 'X' | '^' | '_') => {
                    while let Some(c) = all.next() {
                        if c == '\u{7}' || c == '\u{1b}' && all.next().is_some() {
                            break;
                        }
                    }
                }
                Some('(' | ')' | '*' | '+' | '#' | ' ' | '%') => drop(all.next()),
                _ => {}
            },
            '\n' => s.down(),
            '\r' => s.at.1 = 0,
            '\u{8}' => s.at.1 = s.at.1.saturating_sub(1),
            '\t' => s.at.1 = (s.at.1 / 8 * 8 + 8).min(s.size.0 - 1),
            c if c.is_control() => {}
            c => s.put(c),
        }
    }
    let mut text = String::new();
    for row in &s.rows {
        text.extend(&row.text);
        if !row.on {
            text.truncate(text.trim_end_matches(' ').len());
            text.push('\n');
        }
    }
    text.trim_matches('\n').into()
}

#[cfg(test)]
mod tests {
    use super::plain;

    #[test]
    fn it_reads_as_it_looks() {
        for (output, want) in [
            ("a\r\nb\r\n", "a\nb"),
            ("\u{1b}[31mError\u{1b}[0m: no\r\n", "Error: no"),
            ("10%\r50%\r100%\r\ndone", "100%\ndone"),
            ("nmp\u{8}\u{8}pm i", "npm i"),
            (
                "\u{1b}]0;C:\\me\u{7}C:\\me>\u{1b}]8;;https://a.test\u{1b}\\x\u{1b}]8;;\u{1b}\\",
                "C:\\me>x",
            ),
            ("one\r\ntwo\u{1b}[1;1HONE\u{1b}[2;4H!", "ONE\ntwo!"),
            ("a\u{1b}[3Cb", "a   b"),
            ("a\tb", "a       b"),
            ("keep\r\nold text\r\u{1b}[Knew", "keep\nnew"),
            ("é\u{1b}[2D漢", "漢"),
            ("cut \u{1b}[3", "cut"),
        ] {
            assert_eq!(plain(output, (80, 24)), want, "{output:?}");
        }
    }

    #[test]
    fn a_line_that_was_too_long_is_one_line() {
        assert_eq!(plain("abcdefg\r\nh", (3, 4)), "abcdefg\nh");
    }

    #[test]
    fn what_was_wiped_is_gone() {
        assert_eq!(plain("secret\r\n\u{1b}[2J\u{1b}[Hnew", (80, 24)), "new");
        let far = format!(
            "secret\r\n{}\u{1b}[H\u{1b}[2J\u{1b}[3Jnew",
            "x\r\n".repeat(9)
        );
        assert_eq!(plain(&far, (80, 4)), "new");
        // An editor fills the screen, and is closed again.
        let edits = "$ edit\r\n\u{1b}[?1049h\u{1b}[Hall of a file\u{1b}[?1049l$ ";
        assert_eq!(plain(edits, (80, 24)), "$ edit\n$");
    }

    #[test]
    fn a_lot_of_lines_keeps_the_last() {
        let all: String = (0..20_000).map(|i| format!("{i}\r\n")).collect();
        let text = plain(&all, (80, 24));
        assert!(text.ends_with("19998\n19999") && text.lines().count() <= 8100);
    }

    #[test]
    fn nothing_in_it_can_break_it() {
        let odd = "\u{1b}[999999999999999999999A\u{1b}[0;0H\u{1b}[;H\u{1b}[-1C\u{1b}[5@\u{1b}[9P\u{1b}[9X\u{1b}[1J\u{1b}[1K\u{1b}[3J\u{1b}[?1049l\u{1b}[?1049h\u{1b}[2B\u{1b}[J\u{1b}";
        for size in [(0, 0), (1, 1), (80, 24)] {
            plain(&odd.repeat(3), size);
            plain(&format!("a{odd}b\n\n\n{odd}"), size);
        }
    }
}

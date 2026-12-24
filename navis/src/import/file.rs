//! A CSV file as people make them: its encoding and its separator are guessed, and may be told.

use encoding_rs::Encoding;

/// How many rows, and how many bytes, one import takes.
pub(crate) const MOST_ROWS: usize = 10_000;
pub(crate) const MOST_MEGABYTES: usize = 10;

/// The encodings a file may be said to have, by their names on the web.
pub(crate) const ENCODINGS: [&str; 9] = [
    "UTF-8",
    "UTF-16LE",
    "UTF-16BE",
    "windows-1250",
    "windows-1251",
    "windows-1252",
    "windows-1254",
    "Shift_JIS",
    "GBK",
];

pub(crate) const SEPARATORS: [char; 4] = [',', ';', '\t', '|'];

/// A file read as a table.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Sheet {
    pub headings: Vec<String>,
    pub rows: Vec<Row>,
}

/// A row, and the line of the file it begins at.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Row {
    pub line: u64,
    pub cells: Vec<String>,
}

/// Why a file can't be imported.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Unreadable {
    NotCsv,
    NoRows,
    TooMany(usize),
}

/// The encoding `bytes` are most likely in: what their byte order mark says, else UTF-8 when they
/// are valid in it, else the one Windows programs write: in Cyrillic when they look so, or in the
/// language `lang`.
pub(crate) fn guess_encoding(bytes: &[u8], lang: &str) -> &'static str {
    if let Some((encoding, _)) = Encoding::for_bom(bytes) {
        return encoding.name();
    }
    if std::str::from_utf8(bytes).is_ok() {
        return "UTF-8";
    }
    match lang {
        "ja" => "Shift_JIS",
        "zh_CN" => "GBK",
        _ if looks_cyrillic(bytes) => "windows-1251",
        "uk" => "windows-1251",
        "pl" => "windows-1250",
        "tr" => "windows-1254",
        _ => "windows-1252",
    }
}

/// Whether most letters beyond ASCII stand three or more together: Cyrillic words are made of them,
/// while other languages of Europe have one here and there, or two as in `Größe`.
fn looks_cyrillic(bytes: &[u8]) -> bool {
    let runs = bytes.split(|byte| *byte < 0xC0).map(<[u8]>::len);
    let (all, long) = runs.fold((0, 0), |(all, long), run| {
        (all + run, if run > 2 { long + run } else { long })
    });
    long * 2 > all
}

/// The text of `bytes` in `encoding`, without a byte order mark.
pub(crate) fn decode(bytes: &[u8], encoding: &str) -> Result<String, Unreadable> {
    let encoding = Encoding::for_label(encoding.as_bytes()).unwrap_or(encoding_rs::UTF_8);
    let text = encoding.decode_with_bom_removal(bytes).0;
    // A spreadsheet's own file, or any other that isn't text.
    if text.contains('\0') || bytes.starts_with(b"PK\x03\x04") {
        return Err(Unreadable::NotCsv);
    }
    Ok(text.into_owned())
}

/// What stands between the headings: the separator there are the most of outside quotes.
pub(crate) fn guess_separator(text: &str) -> char {
    let mut counts = [0_usize; SEPARATORS.len()];
    let mut quoted = false;
    for c in text.trim_start().chars() {
        match c {
            '"' => quoted = !quoted,
            '\n' if !quoted => break,
            _ if quoted => {}
            _ => {
                if let Some(at) = SEPARATORS.iter().position(|separator| *separator == c) {
                    counts[at] += 1;
                }
            }
        }
    }
    let most = counts.iter().copied().max().unwrap_or_default();
    // The first of those there are as many of, a comma before the rest.
    let at = counts.iter().position(|count| *count == most).unwrap_or_default();
    SEPARATORS[at]
}

/// Reads `text`: its first row names the columns, and a row with nothing in it is skipped.
pub(crate) fn read(text: &str, separator: char) -> Result<Sheet, Unreadable> {
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(u8::try_from(separator).unwrap_or(b','))
        .from_reader(text.as_bytes());
    let mut lines = Lines { text, at: 0, line: 1 };
    let mut rows = reader.records().filter_map(|record| {
        let record = record.ok()?;
        let cells: Vec<String> = record.iter().map(|cell| cell.trim().to_owned()).collect();
        let line = lines.of(record.position()?.byte());
        cells.iter().any(|cell| !cell.is_empty()).then_some(Row { line, cells })
    });
    let headings = rows.next().ok_or(Unreadable::NoRows)?.cells;
    let rows: Vec<Row> = rows.collect();
    match rows.len() {
        0 => Err(Unreadable::NoRows),
        count if count > MOST_ROWS => Err(Unreadable::TooMany(count)),
        _ => Ok(Sheet { headings, rows }),
    }
}

/// Counts the lines of `text` up to a record. The reader's own count is of where it stopped before the
/// record, which is ahead of the line's end and of empty lines.
struct Lines<'a> {
    text: &'a str,
    at: usize,
    line: u64,
}

impl Lines<'_> {
    fn of(&mut self, byte: u64) -> u64 {
        let bytes = self.text.as_bytes();
        let mut start = usize::try_from(byte).unwrap_or(bytes.len()).min(bytes.len());
        while matches!(bytes.get(start), Some(b'\r' | b'\n')) {
            start += 1;
        }
        // A line ends with `\n`, `\r\n`, or on an old Mac `\r` alone.
        let ends = (self.at..start).filter(|at| match bytes[*at] {
            b'\n' => true,
            b'\r' => bytes.get(at + 1) != Some(&b'\n'),
            _ => false,
        });
        self.line += ends.count() as u64;
        self.at = start;
        self.line
    }
}

impl Sheet {
    /// The first `most` values of the column at `at` that aren't empty.
    pub(crate) fn samples(&self, at: usize, most: usize) -> Vec<&str> {
        self.rows
            .iter()
            .filter_map(|row| row.cells.get(at))
            .map(String::as_str)
            .filter(|cell| !cell.is_empty())
            .take(most)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_from_a_ukrainian_excel_is_read() {
        let (bytes, ..) = encoding_rs::WINDOWS_1251.encode("Назва;Ціна\r\nЯкір;12,50\r\n");
        let encoding = guess_encoding(&bytes, "uk");
        assert_eq!(encoding, "windows-1251");
        let text = decode(&bytes, encoding).unwrap();
        let sheet = read(&text, guess_separator(&text)).unwrap();
        assert_eq!(sheet.headings, ["Назва", "Ціна"]);
        assert_eq!(sheet.rows[0].cells, ["Якір", "12,50"]);
        assert_eq!(sheet.rows[0].line, 2);
    }

    #[test]
    fn cyrillic_is_known_in_any_language_and_other_words_aren_t_it() {
        let (cyrillic, ..) = encoding_rs::WINDOWS_1251.encode("SKU;Назва\nR-1;Якірний ланцюг 8 мм\n");
        for lang in ["en", "de", "uk", "pl"] {
            assert_eq!(guess_encoding(&cyrillic, lang), "windows-1251");
        }
        for text in [
            "Größe;Übergröße\nMüller;Straße",
            "Été;Créée\nnaïve;Noël",
            "Año;Descripción\nniño;corazón",
        ] {
            let (bytes, ..) = encoding_rs::WINDOWS_1252.encode(text);
            assert_eq!(guess_encoding(&bytes, "en"), "windows-1252", "{text}");
        }
        let (polish, ..) = encoding_rs::WINDOWS_1250.encode("Nazwa\nŻółta łódź;Gęś");
        assert_eq!(guess_encoding(&polish, "pl"), "windows-1250");
    }

    #[test]
    fn a_byte_order_mark_says_the_encoding_and_isn_t_a_heading() {
        assert_eq!(guess_encoding("\u{feff}Name".as_bytes(), "uk"), "UTF-8");
        assert_eq!(decode("\u{feff}Name".as_bytes(), "UTF-8").unwrap(), "Name");
        let wide: Vec<u8> = "\u{feff}Name\tPrice"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(guess_encoding(&wide, "en"), "UTF-16LE");
        assert_eq!(guess_separator(&decode(&wide, "UTF-16LE").unwrap()), '\t');
    }

    #[test]
    fn separators_in_quotes_don_t_count() {
        assert_eq!(guess_separator("\"a;b;c;d\",Name,Price\n1;2;3;4;5"), ',');
        assert_eq!(guess_separator("Name"), ',');
        assert_eq!(guess_separator("Name|Price"), '|');
    }

    #[test]
    fn empty_rows_are_skipped_and_lines_still_counted() {
        let sheet = read("Name,Note\n\"Rope\",\"two\nlines\"\n,\n\nAnchor\n", ',').unwrap();
        let rows: Vec<_> = sheet.rows.iter().map(|row| (row.line, row.cells[0].as_str())).collect();
        assert_eq!(rows, [(2, "Rope"), (6, "Anchor")]);
        assert_eq!(sheet.samples(1, 3), ["two\nlines"]);
    }

    #[test]
    fn what_can_t_be_imported_says_why() {
        assert_eq!(decode(b"PK\x03\x04sheet", "UTF-8"), Err(Unreadable::NotCsv));
        assert_eq!(read("", ','), Err(Unreadable::NoRows));
        assert_eq!(read("Name,Price\n", ','), Err(Unreadable::NoRows));
        let long = format!("Name\n{}", "x\n".repeat(MOST_ROWS + 1));
        assert_eq!(read(&long, ','), Err(Unreadable::TooMany(MOST_ROWS + 1)));
    }
}

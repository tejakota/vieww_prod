use super::*;

/// The same ten holidays, as different programs write them.
fn expected() -> Vec<(String, &'static str)> {
    [
        ("2027-01-01", "New Year's Day"),
        ("2027-01-15", "Pongal / Makar Sankranti"),
        ("2027-01-26", "Republic Day"),
        ("2027-03-22", "Holi"),
        ("2027-03-26", "Good Friday"),
        ("2027-04-07", "Ugadi"),
        ("2027-08-15", "Independence Day"),
        ("2027-10-02", "Gandhi Jayanti"),
        ("2027-10-29", "Diwali"),
        ("2027-12-25", "Christmas Day"),
    ]
    .into_iter()
    .map(|(d, n)| (d.to_owned(), n))
    .collect()
}

fn file(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/files/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

#[test]
fn a_holiday_list_reads_the_same_from_every_program() {
    // Excel new and old, a web page called .xls; LibreOffice's, ReportLab's
    // and Chrome's PDFs, as tables and as a letter.
    for name in ["sheet.xlsx", "words.xlsx", "sheet.xls", "portal.xls", "office.pdf", "table.pdf", "letter.pdf", "chrome.pdf"] {
        let rows = rows(&file(name)).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        // The wrong year on purpose: the list says which it is for.
        let found: Vec<(String, String)> = holidays(&rows, 2031).into_iter().map(|(d, n)| (d.iso(), n)).collect();
        let found: Vec<(String, &str)> = found.iter().map(|(d, n)| (d.clone(), n.as_str())).collect();
        assert_eq!(found, expected(), "{name}\n{rows:#?}");
    }
}

#[test]
fn what_cannot_be_read_says_why() {
    assert_eq!(rows(&file("scan.pdf")), Err(Trouble::Picture));
    assert_eq!(rows(&file("locked.pdf")), Err(Trouble::Locked));
    assert_eq!(rows(b"\x89PNG\r\n\x1a\n\0\0"), Err(Trouble::Unknown));
    assert_eq!(rows(b"PK\x03\x04 and then nothing"), Err(Trouble::Damaged));
    assert_eq!(rows(&vec![b' '; MOST + 1]), Err(Trouble::TooBig));
}

#[test]
fn a_csv_and_awkward_rows() {
    let of = |text: &str| holidays(&rows(text.as_bytes()).unwrap(), 2027).into_iter().map(|(d, n)| format!("{} {n}", d.iso())).collect::<Vec<_>>();
    assert_eq!(of("Date,Holiday,Kind\n22-03-2027,Holi,Restricted holiday\n\"January 26, 2027\",Republic Day,Gazetted holiday\n"), ["2027-01-26 Republic Day", "2027-03-22 Holi"]);
    // Excel's own count of days, a half-day column, and a line about the paper.
    assert_eq!(of("1;46468;Holi;0.5\n2;46472;Good Friday;1\nIssued on 1 December 2027;;;\n"), ["2027-03-22 Holi", "2027-03-26 Good Friday"]);
    assert!(of("nothing here\nto see, at all\n").is_empty());
}

/// A file damaged anywhere is refused or half read. It never stops the app.
#[test]
fn damaged_files_do_no_harm() {
    let mut seed = 0x9E37_79B9_u32;
    let mut roll = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as usize % n
    };
    for name in ["sheet.xlsx", "sheet.xls", "table.pdf", "letter.pdf", "chrome.pdf", "office.pdf"] {
        let whole = file(name);
        for round in 0..120 {
            let mut bytes = whole.clone();
            if round % 4 == 0 {
                bytes.truncate(roll(whole.len()));
            }
            for _ in 0..=roll(12) {
                if !bytes.is_empty() {
                    let at = roll(bytes.len());
                    bytes[at] = u8::try_from(roll(256)).unwrap();
                }
            }
            if let Ok(rows) = rows(&bytes) {
                let _ = holidays(&rows, 2027);
            }
        }
    }
}

/// Printed from a sheet whose columns were too narrow: names are cut off and
/// touch the next cell's words, and three dates came out as "###". What is on
/// the page is read, and one cell's words do not run into the next one's.
#[test]
fn cells_that_touch_stay_apart() {
    let found = holidays(&rows(&file("narrow.pdf")).unwrap(), 2027);
    let names: Vec<&str> = found.iter().map(|(_, n)| n.as_str()).collect();
    assert_eq!(names, ["New Year's", "Pongal / M", "Republic D", "Ugadi", "Gandhi Jay", "Diwali", "Christmas"]);
}

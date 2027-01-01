//! What holds for the reports on any document, asked of documents put together
//! at random. The tests beside each rule say what it reports. These say that a
//! report names a place the document has, which a new rule or an update of the
//! parser can break in a shape nobody wrote a test for.

use std::path::PathBuf;

use comrak::Arena;
use mado::service::Linter;
use mado::{Config, Document, Rule};
use miette::Result;
use rand::rngs::Xoshiro256PlusPlus;
use rand::{RngExt as _, SeedableRng as _};

/// What the documents are put together from: what opens or closes a block or an
/// inline, and some text to go between them.
///
/// A character reference is not among them. MD037 gives a column in the text it
/// stands for rather than on the line, which `Document` has written down.
#[rustfmt::skip]
const FRAGMENTS: &[&str] = &[
    "\n", "\n", "\n", "\n\n", " ", "  ", "    ", "\t",
    "# ", "###### ", "#", "===", "---", "- ", "-", "* ", "+ ", "1. ", "2) ", "- [ ] ", "> ",
    "`", "``", "```", "~~~", "*", "**", "_", "__", "\\", "!", "$ ",
    "<b>", "</b>", "<div>", "<!-- c -->", "<http://a.b>", "http://a.b",
    "[a]", "[a](b)", "[a](\nb)", "![a](b)", "[a]: b", "[a]: b\n\"c\"\n", "[^1]", "[^1]: c",
    "|", "\\|", "| a | b |\n|---|---|\n",
    "a", "b c", "\u{e9}", "\u{65e5}\u{672c}", "\u{200b}", "\0",
];

/// What a few seconds of `cargo test` have room for. Raise it to look further,
/// as when comrak is updated.
const DOCUMENTS: usize = 20_000;

/// The rule, the line and the column of each report, sorted.
fn reports(linter: &Linter, text: &str) -> Result<Vec<(String, usize, usize)>> {
    let arena = Arena::new();
    let doc = Document::new(&arena, PathBuf::from("test.md"), text.to_owned())?;
    let mut reports: Vec<_> = linter
        .check(&doc)?
        .iter()
        .map(|violation| {
            let start = violation.position().start;
            (violation.name().to_owned(), start.line, start.column)
        })
        .collect();
    reports.sort();
    Ok(reports)
}

/// Whether `written`, the line from the column reported, begins with what the
/// rule is about. A wrong place can still be one the document has.
fn is_subject(rule: &str, written: &[u8]) -> bool {
    match rule {
        "MD033" => written.starts_with(b"<"),
        "MD034" => written.starts_with(b"http://"),
        "MD037" => written.starts_with(b"*") || written.starts_with(b"_"),
        "MD038" => written.starts_with(b"`"),
        _ => true,
    }
}

/// The first thing wrong with the reports on `text`.
fn problem(linter: &Linter, text: &str) -> Result<Option<String>> {
    let reports = reports(linter, text)?;
    let lines: Vec<_> = text.lines().collect();

    for (rule, line, column) in &reports {
        // The column past the end of the line is where something missing goes.
        // MD013 counts bytes, so its column can be one inside a character.
        let written = line
            .checked_sub(1)
            .and_then(|index| lines.get(index))
            .and_then(|line| line.as_bytes().get(column.checked_sub(1)?..));

        if !written.is_some_and(|written| is_subject(rule, written)) {
            return Ok(Some(format!("{rule} names {line}:{column}")));
        }
    }

    for ending in ["\r\n", "\r"] {
        let other = self::reports(linter, &text.replace('\n', ending))?;
        if other != reports {
            return Ok(Some(format!("{ending:?} changes {reports:?} to {other:?}")));
        }
    }

    Ok(None)
}

#[test]
fn reports_name_a_place_in_the_document() -> Result<()> {
    let linter = Linter::new(Vec::<Rule>::from(&Config::default().lint));
    // Seeded, so that a failure comes from the change and not from the run.
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(0);

    for _ in 0..DOCUMENTS {
        let length = rng.random_range(1..=14);
        let mut document: Vec<_> = (0..length)
            .map(|_| FRAGMENTS[rng.random_range(0..FRAGMENTS.len())])
            .collect();

        let Some(mut found) = problem(&linter, &document.concat())? else {
            continue;
        };

        // Leave out what the problem does not need, for a test to keep.
        for index in (0..document.len()).rev() {
            let fragment = document.remove(index);
            match problem(&linter, &document.concat())? {
                Some(smaller) => found = smaller,
                None => document.insert(index, fragment),
            }
        }

        panic!("{found}\nin {:?}", document.concat());
    }

    Ok(())
}

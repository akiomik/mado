extern crate alloc;

use alloc::borrow::Cow;
use std::sync::LazyLock;

use comrak::nodes::{AstNode, NodeValue, Sourcepos};
use miette::Result;
use regex::Regex;

use crate::{Document, violation::Violation};

use super::{Metadata, RuleLike, Tag};

#[derive(Debug, Default, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct MD037;

impl MD037 {
    const METADATA: Metadata = Metadata {
        name: "MD037",
        description: "Spaces inside emphasis markers",
        tags: &[Tag::Whitespace, Tag::Emphasis],
        aliases: &["no-space-in-emphasis"],
    };

    #[inline]
    #[must_use]
    pub const fn new() -> Self {
        Self {}
    }
}

impl RuleLike for MD037 {
    #[inline]
    fn metadata(&self) -> &'static Metadata {
        &Self::METADATA
    }

    #[inline]
    fn check(&self, doc: &Document) -> Result<Vec<Violation>> {
        static RE: LazyLock<Regex> = LazyLock::new(|| {
            #[allow(clippy::unwrap_used)]
            Regex::new(r"(?:\s\*\s.+\*)|(?:\s\*\*\s.+\*\*)|(?:\s_\s.+_)|(?:\s__\s.+__)|(?:\*.+\s\*\s)|(?:\*\*.+\s\*\*\s)|(?:_.+\s_\s)|(?:__.+\s__\s)").unwrap()
        });

        let mut violations = vec![];

        // A pair of markers can be written on either side of an inline that
        // CommonMark gives a node of its own — a code span, a raw HTML inline,
        // a link or an image — and the text around it is then two text nodes,
        // neither holding both markers. So the search runs over each stretch of
        // a line that text nodes and such inlines cover side by side, with every
        // inline stood in for by as many letters as it was written with: its own
        // markers are its own, and a letter keeps every column where it is.
        //
        // Only the inlines a paragraph, a heading or a table cell holds are
        // joined. The text inside a link, an image or an emphasis is searched
        // a node at a time, as before, so a pair split by an inline written
        // inside one of those is not seen. Each inline is then measured once,
        // where measuring every one in every inline around it would cost the
        // square of how deep they are nested.
        for parent in doc.ast.descendants() {
            let joins = matches!(
                parent.data.borrow().value,
                NodeValue::Paragraph | NodeValue::Heading(_) | NodeValue::TableCell
            );
            let mut run: Option<Run> = None;

            for child in parent.children() {
                let piece = Piece::of(doc, child, joins);

                match (run.as_mut(), piece) {
                    (Some(current), Some(piece)) if joins && current.continues_with(&piece) => {
                        current.push(piece);
                    }
                    (_, piece) => {
                        if let Some(done) = run.take() {
                            self.check_run(doc, &done, &RE, &mut violations);
                        }
                        run = piece.filter(|piece| piece.is_text).map(Run::from);
                    }
                }
            }

            if let Some(done) = run {
                self.check_run(doc, &done, &RE, &mut violations);
            }
        }

        Ok(violations)
    }
}

impl MD037 {
    fn check_run(&self, doc: &Document, run: &Run, re: &Regex, violations: &mut Vec<Violation>) {
        // A text node that holds a spaced pair on its own is reported for it,
        // as it always was. The run is searched only where none does, so that
        // joining the nodes adds the pairs an inline split and takes none away:
        // a search over the joined text would run one node's pair into the
        // next node's.
        let mut found = false;
        for (column, text) in &run.texts {
            if let Some(m) = re.find(text) {
                self.report(doc, run.position, *column, m, violations);
                found = true;
            }
        }

        if found || !run.joined {
            return;
        }

        if let Some(m) = re.find(&run.text) {
            self.report(doc, run.position, run.column, m, violations);
        }
    }

    fn report(
        &self,
        doc: &Document,
        mut position: Sourcepos,
        column: usize,
        m: regex::Match<'_>,
        violations: &mut Vec<Violation>,
    ) {
        // The offsets are counted off one line, so the span is that line's.
        // comrak ends a text node on another only where the position is one
        // `written_text_without_escapes` cannot read the line for, and the
        // offsets are the start line's there too.
        position.end.line = position.start.line;

        // NOTE: m.start and m.end start from 0, and count off `column`, which
        //       is where the searched text starts on the line.
        //
        // Every alternative is anchored by the whitespace on one side of the
        // emphasis — before a start marker, after an end one — and what is
        // reported is the emphasis. The anchor comes off whichever end carries
        // it, and off by however wide it is: `\s` is any whitespace and not the
        // space alone, so it is a tab, or the two bytes of a no-break space, or
        // the three of an ideographic one. Trimming both ends is one way of
        // saying that, the alternative that anchors an end has nothing to trim
        // off the other.
        let matched = m.as_str();
        let start = m.start() + matched.len() - matched.trim_start().len();
        let end = m.end() - (matched.len() - matched.trim_end().len());

        position.start.column = column + start;
        position.end.column = column + end - 1;

        violations.push(self.to_violation(doc.path.clone(), position));
    }
}

/// A node a search for spaced emphasis reads, as the text it stands for on its
/// line and the column that text starts at.
struct Piece {
    position: Sourcepos,
    column: usize,
    text: String,
    is_text: bool,
    /// Whether `text` is the slice of the line it starts at `column` on. A text
    /// node whose line cannot be read answers with its literal, which is
    /// measured as before but cannot be joined to what is beside it.
    on_line: bool,
}

impl Piece {
    fn of<'a>(doc: &Document, node: &'a AstNode<'a>, joins: bool) -> Option<Self> {
        let data = node.data.borrow();
        let position = data.sourcepos;

        match &data.value {
            NodeValue::Text(literal) => {
                // The line the node was written on rather than its literal,
                // whose offsets stop naming columns as soon as an escape is
                // resolved out of it, and with the escapes on that line masked
                // out: a marker the author escaped is not one, and this regex
                // looks for markers in places that have nothing before them for
                // it to check.
                let (text, column, on_line) =
                    match doc.source_text_without_escapes(position, literal) {
                        Some((text, column)) => (text, column, true),
                        // The literal stands in for a line that does not
                        // read back: measured on its own, joined to nothing.
                        None => (
                            Cow::Borrowed(&literal[..]),
                            doc.written_position(position).start.column,
                            false,
                        ),
                    };
                Some(Self {
                    position,
                    column,
                    text: text.into_owned(),
                    is_text: true,
                    on_line,
                })
            }
            // An inline is not measured: the text on either side of it is,
            // and the columns between the two are the inline's. Measuring it
            // would read its line once for every inline before it.
            NodeValue::Code(_)
            | NodeValue::HtmlInline(_)
            | NodeValue::Link(_)
            | NodeValue::Image(_)
                if joins =>
            {
                Some(Self {
                    position,
                    column: 0,
                    text: String::new(),
                    is_text: false,
                    on_line: position.start.line == position.end.line,
                })
            }
            _ => None,
        }
    }
}

/// Text written side by side on one line, read as one string, with the
/// columns of every inline between two texts stood in for by letters.
struct Run {
    position: Sourcepos,
    column: usize,
    text: String,
    /// The text pieces on their own, each with the column it starts at.
    texts: Vec<(usize, String)>,
    /// Whether an inline has been read since the last text.
    after_inline: bool,
    /// Whether the text holds the columns of an inline between two texts.
    joined: bool,
    on_line: bool,
}

impl From<Piece> for Run {
    fn from(piece: Piece) -> Self {
        let mut run = Self {
            position: piece.position,
            column: piece.column,
            text: String::new(),
            texts: vec![],
            after_inline: false,
            joined: false,
            on_line: piece.on_line,
        };
        run.push(piece);
        run
    }
}

impl Run {
    const fn end(&self) -> usize {
        self.column + self.text.len()
    }

    /// An inline on the run's line continues it, and so does the text after
    /// one, as long as it starts past the run's end: the columns between are
    /// the inline's. comrak merges text written side by side into one node, so
    /// text straight after text is not joined.
    const fn continues_with(&self, piece: &Piece) -> bool {
        self.on_line
            && piece.on_line
            && piece.position.start.line == self.position.start.line
            && (!piece.is_text || (self.after_inline && piece.column > self.end()))
    }

    fn push(&mut self, piece: Piece) {
        if !piece.is_text {
            self.after_inline = true;
            return;
        }
        if self.after_inline {
            let gap = piece.column - self.end();
            self.text.push_str(&"x".repeat(gap));
            self.after_inline = false;
            self.joined = true;
        }
        self.text.push_str(&piece.text);
        self.texts.push((piece.column, piece.text));
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use comrak::{Arena, nodes::Sourcepos};
    use indoc::indoc;
    use pretty_assertions::assert_eq;

    use super::*;

    // A bare URL is a link to GFM's autolink extension, and a link splits the
    // text node it was written in. MD037 matches an emphasis pair inside one
    // text node, so a pair written around a URL would stop matching if the rule
    // read a tree the extension had been applied to. Only MD034 reads one.
    #[test]
    fn check_errors_with_bare_url_inside_emphasis() -> Result<()> {
        let text = "x * a http://www.example.com/ b * y".to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path.clone(), text)?;
        let rule = MD037::new();
        let actual = rule.check(&doc)?;
        let expected = vec![rule.to_violation(path, Sourcepos::from((1, 3, 1, 33)))];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_errors() -> Result<()> {
        let text = indoc! {"
            Here is some ** bold ** text.

            Here is some * italic * text.

            Here is some more __ bold __ text.

            Here is some more _ italic _ text.
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path.clone(), text)?;
        let rule = MD037::new();
        let actual = rule.check(&doc)?;
        let expected = vec![
            rule.to_violation(path.clone(), Sourcepos::from((1, 14, 1, 23))),
            rule.to_violation(path.clone(), Sourcepos::from((3, 14, 3, 23))),
            rule.to_violation(path.clone(), Sourcepos::from((5, 19, 5, 28))),
            rule.to_violation(path, Sourcepos::from((7, 19, 7, 28))),
        ];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_errors_with_space() -> Result<()> {
        let text = indoc! {"
            Here is some **bold ** text.

            Here is some * italic* text.

            Here is some more __bold __ text.

            Here is some more _ italic_ text.
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path.clone(), text)?;
        let rule = MD037::new();
        let actual = rule.check(&doc)?;
        let expected = vec![
            rule.to_violation(path.clone(), Sourcepos::from((1, 14, 1, 22))),
            rule.to_violation(path.clone(), Sourcepos::from((3, 14, 3, 22))),
            rule.to_violation(path.clone(), Sourcepos::from((5, 19, 5, 27))),
            rule.to_violation(path, Sourcepos::from((7, 19, 7, 27))),
        ];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_no_errors() -> Result<()> {
        let text = indoc! {"
            Here is some **bold** text.

            Here is some *italic* text.

            Here is some more __bold__ text.

            Here is some more _italic_ text.
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path, text)?;
        let rule = MD037::new();
        let actual = rule.check(&doc)?;
        let expected = vec![];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_no_errors_nested() -> Result<()> {
        let text = indoc! {"
            Here is ** some **bold** text ** .

            Here is * some *italic* text * .

            Here is some __ more __bold__ text __ .

            Here is some _ more _italic_ text _ .
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path, text)?;
        let rule = MD037::new();
        let actual = rule.check(&doc)?;
        let expected = vec![];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_no_errors_with_emoji() -> Result<()> {
        let text = "This is an emoji :white_check_mark:".to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path, text)?;
        let rule = MD037::new();
        let actual = rule.check(&doc)?;
        let expected = vec![];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_no_errors_start_marker() -> Result<()> {
        let text = indoc! {"
            Here is some **bold **text.

            Here is some *italic *text.

            Here is some more __bold __text.

            Here is some more _italic _text.
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path, text)?;
        let rule = MD037::new();
        let actual = rule.check(&doc)?;
        let expected = vec![];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_no_errors_end_marker() -> Result<()> {
        let text = indoc! {"
            Here is some** bold** text.

            Here is some* italic* text.

            Here is some more__ bold__ text.

            Here is some more_ italic_ text.
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path, text)?;
        let rule = MD037::new();
        let actual = rule.check(&doc)?;
        let expected = vec![];
        assert_eq!(actual, expected);
        Ok(())
    }

    // comrak unescapes a table cell before parsing its inlines, so the columns
    // it reports from inside one are short a byte for every `\|` written before
    // them. The rule adds its own offsets on top of a start that has already
    // been shifted, and both are put back together.
    #[test]
    fn check_errors_with_escaped_pipe_in_table() -> Result<()> {
        let text = indoc! {r"
            | a | b |
            | --- | --- |
            | x\|y ** b ** | c |
            | x\|y\|z ** b ** | c |
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path.clone(), text)?;
        let rule = MD037::new();
        let actual = rule.check(&doc)?;
        let expected = vec![
            rule.to_violation(path.clone(), Sourcepos::from((3, 8, 3, 14))),
            rule.to_violation(path, Sourcepos::from((4, 11, 4, 17))),
        ];
        assert_eq!(actual, expected);
        Ok(())
    }

    // A backslash escape is resolved before the text node's literal is built,
    // so the literal is a byte shorter than the line for each one and the
    // marker's offset in it names a column to the left of where it was written.
    // The line is measured instead, and the escape keeps its two columns.
    #[test]
    fn check_errors_with_escaped_punctuation() -> Result<()> {
        let text = indoc! {r"
            x \. y ** b ** z

            | a | b |
            | --- | --- |
            | x \. y ** b ** | c |
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path.clone(), text)?;
        let rule = MD037::new();
        let actual = rule.check(&doc)?;
        let expected = vec![
            rule.to_violation(path.clone(), Sourcepos::from((1, 8, 1, 14))),
            rule.to_violation(path, Sourcepos::from((5, 10, 5, 16))),
        ];
        assert_eq!(actual, expected);
        Ok(())
    }

    // Outside a table cell and the paragraph comrak splits off a header row,
    // `\|` is resolved by the inline parser like any other escape, so it costs
    // the literal a byte there rather than shifting the columns comrak reports.
    #[test]
    fn check_errors_with_escaped_pipe_outside_table() -> Result<()> {
        let text = "see x\\|y\\|z ** b ** w".to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path.clone(), text)?;
        let rule = MD037::new();
        let actual = rule.check(&doc)?;
        let expected = vec![rule.to_violation(path, Sourcepos::from((1, 13, 1, 19)))];
        assert_eq!(actual, expected);
        Ok(())
    }

    // An escaped marker reaches the literal as a bare one, so a match could
    // begin at a marker that is not one and name a column that holds neither of
    // the markers on the line. The line keeps the backslash that guards it, and
    // the match begins at the emphasis that is really there.
    #[test]
    fn check_errors_with_escaped_marker() -> Result<()> {
        let text = "x \\* y ** b ** z".to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path.clone(), text)?;
        let rule = MD037::new();
        let actual = rule.check(&doc)?;
        let expected = vec![rule.to_violation(path, Sourcepos::from((1, 8, 1, 14)))];
        assert_eq!(actual, expected);
        Ok(())
    }

    // Emphasis an author escaped is text, and a pair of escaped markers is not
    // emphasis with spaces inside it. Against the literal both escapes were
    // gone and the pair read as a violation the document does not have.
    //
    // The escapes are masked out of the search rather than guarded against
    // inside it, because the regex looks for a marker in four places that have
    // nothing before them to check: the closing marker of each start-marker
    // alternative, and the opening marker of each end-marker one. A backslash
    // left on the line is also a byte for `.+` to match, so the search reaches
    // further along the line than the literal ever let it.
    #[test]
    fn check_no_errors_with_escaped_markers() -> Result<()> {
        let text = indoc! {r"
            x \* y \* z

            a b \_ * \*

            a \* b * c

            a * b \*
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path, text)?;
        let rule = MD037::new();
        let actual = rule.check(&doc)?;
        let expected = vec![];
        assert_eq!(actual, expected);
        Ok(())
    }

    // comrak measures a node from the byte its literal begins with, so a node
    // beginning with an escape is reported from the byte the escape wrote and
    // not from the backslash. Taking the slice from the backslash is what keeps
    // the escapes after it from being read a byte early — and here it is what
    // keeps a real marker from being masked as an escaped one, the `\\` of `\\\\`
    // having been read as the escape of the `*` after it.
    #[test]
    fn check_errors_with_escape_at_start_of_node() -> Result<()> {
        let text = r"\\* a * b".to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path.clone(), text)?;
        let rule = MD037::new();
        let actual = rule.check(&doc)?;
        let expected = vec![rule.to_violation(path, Sourcepos::from((1, 3, 1, 7)))];
        assert_eq!(actual, expected);
        Ok(())
    }

    // And a node beginning at an escaped marker is reported from the marker, so
    // the backslash that escaped it is outside the columns comrak gives and the
    // mask cannot see it there either. `* a * b` is one unpaired marker and an
    // escaped one, which is no emphasis at all.
    #[test]
    fn check_no_errors_with_escaped_marker_at_start_of_node() -> Result<()> {
        let text = indoc! {r"
            `c`\* a * b

            **z**\* a * b
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path, text)?;
        let rule = MD037::new();
        let actual = rule.check(&doc)?;
        let expected = vec![];
        assert_eq!(actual, expected);
        Ok(())
    }

    // The regex anchors a start marker to `\s`, which is a tab as much as a
    // space, and the report belongs on the marker either way.
    #[test]
    fn check_errors_with_tab_before_marker() -> Result<()> {
        let text = "x\t** b ** y".to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path.clone(), text)?;
        let rule = MD037::new();
        let actual = rule.check(&doc)?;
        let expected = vec![rule.to_violation(path, Sourcepos::from((1, 3, 1, 9)))];
        assert_eq!(actual, expected);
        Ok(())
    }

    // `\s` is whatever is whitespace and not what is one byte of it, so the
    // anchor comes off by its own width rather than by one: a no-break space is
    // two bytes, and a column one inside it is not a column of the line at all.
    // This is the end marker's anchor, which is trimmed off the end.
    #[test]
    fn check_errors_with_multibyte_space_after_marker() -> Result<()> {
        let text = "x** b **\u{a0}y".to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path.clone(), text)?;
        let rule = MD037::new();
        let actual = rule.check(&doc)?;
        let expected = vec![rule.to_violation(path, Sourcepos::from((1, 2, 1, 8)))];
        assert_eq!(actual, expected);
        Ok(())
    }

    // And this is the start marker's, which is trimmed off the start.
    #[test]
    fn check_errors_with_multibyte_space_before_marker() -> Result<()> {
        let text = "x\u{a0}** b ** y".to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path.clone(), text)?;
        let rule = MD037::new();
        let actual = rule.check(&doc)?;
        let expected = vec![rule.to_violation(path, Sourcepos::from((1, 4, 1, 10)))];
        assert_eq!(actual, expected);
        Ok(())
    }

    // CommonMark gives a code span, a raw HTML inline and a link nodes of their
    // own, so the text around one is two text nodes. A pair of markers written
    // around such an inline is still spaced emphasis.
    #[test]
    fn check_errors_with_inline_between_markers() -> Result<()> {
        let text = indoc! {"
            x ** `c` ** y

            x ** <br> ** y

            x ** [a](b) ** y

            x * ![a](b) * y
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path.clone(), text)?;
        let rule = MD037::new();
        let actual = rule.check(&doc)?;
        let expected = vec![
            rule.to_violation(path.clone(), Sourcepos::from((1, 3, 1, 11))),
            rule.to_violation(path.clone(), Sourcepos::from((3, 3, 3, 12))),
            rule.to_violation(path.clone(), Sourcepos::from((5, 3, 5, 14))),
            rule.to_violation(path, Sourcepos::from((7, 3, 7, 13))),
        ];
        assert_eq!(actual, expected);
        Ok(())
    }

    // The markers of an inline's own contents are the inline's: a marker inside
    // a code span or a link pairs with nothing outside it.
    #[test]
    fn check_no_errors_with_markers_inside_inline() -> Result<()> {
        let text = indoc! {"
            x `a ** b` ** y

            x [a ** b](c) ** y

            **a** `c` **b**
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path, text)?;
        let rule = MD037::new();
        let actual = rule.check(&doc)?;
        let expected = vec![];
        assert_eq!(actual, expected);
        Ok(())
    }

    // An inline written over more than one line has no single column range to
    // stand in for, so it ends a run: markers on either side of it are not
    // read as one pair, while a pair after it on its own line still is.
    #[test]
    fn check_errors_with_inline_over_two_lines() -> Result<()> {
        let text = indoc! {"
            x ** `c
            d` y ** e ** z

            x ** [a
            b](c) ** y
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path.clone(), text)?;
        let rule = MD037::new();
        let actual = rule.check(&doc)?;
        let expected = vec![rule.to_violation(path, Sourcepos::from((2, 6, 2, 12)))];
        assert_eq!(actual, expected);
        Ok(())
    }

    // A text node whose source cannot be read back from its line is measured
    // on its own, as before, and joined to nothing: a character reference that
    // happens to be as long as the escape before it would otherwise let a
    // marker the author escaped pair with a real one.
    #[test]
    fn check_no_errors_with_unverified_text_beside_inline() -> Result<()> {
        let text = "x \\* &nGt; `c` * y".to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path, text)?;
        let rule = MD037::new();
        let actual = rule.check(&doc)?;
        let expected = vec![];
        assert_eq!(actual, expected);
        Ok(())
    }

    // Images nested in images are each measured once, rather than once for
    // every image they are written in.
    #[test]
    fn check_no_errors_with_deeply_nested_images() -> Result<()> {
        let depth = 20_000;
        let text = format!("{}a{}", "![".repeat(depth), "](u)".repeat(depth));
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path, text)?;
        let rule = MD037::new();
        let actual = rule.check(&doc)?;
        let expected = vec![];
        assert_eq!(actual, expected);
        Ok(())
    }

    // A table cell of many escaped pipes between inlines is measured once,
    // rather than once for every inline in it.
    #[test]
    fn check_no_errors_with_many_inlines_in_a_table_cell() -> Result<()> {
        let cell = "`\\|`<i>".repeat(20_000);
        let text = format!("| a |\n|---|\n| {cell} |\n");
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path, text)?;
        let rule = MD037::new();
        let actual = rule.check(&doc)?;
        let expected = vec![];
        assert_eq!(actual, expected);
        Ok(())
    }

    // Each text node that holds a pair on its own is still reported for it,
    // rather than the run reporting one span across both.
    #[test]
    fn check_errors_with_pairs_on_both_sides_of_inline() -> Result<()> {
        let text = "x ** a ** `c` y ** b ** z".to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path.clone(), text)?;
        let rule = MD037::new();
        let actual = rule.check(&doc)?;
        let expected = vec![
            rule.to_violation(path.clone(), Sourcepos::from((1, 3, 1, 9))),
            rule.to_violation(path, Sourcepos::from((1, 17, 1, 23))),
        ];
        assert_eq!(actual, expected);
        Ok(())
    }
}

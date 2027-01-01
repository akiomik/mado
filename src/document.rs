extern crate alloc;

use alloc::borrow::Cow;
use core::cell::OnceCell;
use core::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use comrak::nodes::{AstNode, NodeValue, Sourcepos};
use comrak::{Arena, Options, parse_document};
use miette::IntoDiagnostic as _;
use miette::Result;

#[derive(Clone)]
#[non_exhaustive]
pub struct Document<'a> {
    pub path: PathBuf,
    pub ast: &'a AstNode<'a>,

    /// The same document parsed with GFM's autolink extension on, which MD034
    /// walks and no other rule does.
    ///
    /// The extension does not only add links: a bare URL splits the text node
    /// it was written in, and MD020, MD036 and MD037 each read a text node
    /// whole. Each has a test that fails if it is pointed here.
    ///
    /// Filled on the first ask, so a run without MD034 in it never parses
    /// twice.
    autolink_ast: OnceCell<&'a AstNode<'a>>,

    /// What the second parse takes, kept for as long as it might be asked for.
    /// The arena is the one `ast` was built in, so both trees live as long as
    /// the document does.
    arena: &'a Arena<'a>,
    options: Options<'static>,

    pub text: String,
    pub lines: Vec<String>,
}

// Written out because the arena cannot be derived through: it is comrak's, and
// `typed_arena::Arena` has no `Debug`. Every field a caller could want is here,
// and the arena is what `finish_non_exhaustive` stands for.
impl fmt::Debug for Document<'_> {
    #[inline]
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Document")
            .field("path", &self.path)
            .field("ast", &self.ast)
            .field("autolink_ast", &self.autolink_ast)
            .field("options", &self.options)
            .field("text", &self.text)
            .field("lines", &self.lines)
            .finish_non_exhaustive()
    }
}

impl<'a> Document<'a> {
    #[inline]
    pub fn new(arena: &'a Arena<'a>, path: PathBuf, text: String) -> Result<Self> {
        let mut options = Options::default();
        options.extension.front_matter_delimiter = Some("---".to_owned());
        options.extension.table = true;
        let ast = parse_document(arena, &text, &options);
        let lines = Self::split_source_lines(&text);

        Ok(Self {
            path,
            ast,
            autolink_ast: OnceCell::new(),
            arena,
            options,
            text,
            lines,
        })
    }

    /// Split on `CommonMark` line endings without normalizing the source text.
    fn split_source_lines(mut text: &str) -> Vec<String> {
        let mut lines = Vec::new();
        while let Some(index) = text.find(['\r', '\n']) {
            let (line, ending) = text.split_at(index);
            lines.push(line.to_owned());
            text = ending.strip_prefix("\r\n").unwrap_or_else(|| &ending[1..]);
        }
        if !text.is_empty() {
            lines.push(text.to_owned());
        }
        lines
    }

    /// The document parsed with GFM's autolink extension on, for MD034.
    ///
    /// Taken on the first ask, because MD034 is the only rule that asks and a
    /// run it is not in should not pay for it. See the field of the same name.
    #[inline]
    #[must_use]
    pub fn autolink_ast(&self) -> &'a AstNode<'a> {
        self.autolink_ast.get_or_init(|| {
            Self::parse_with_autolink(self.arena, &self.text, &self.options, self.ast)
        })
    }

    /// [`Document::autolink_ast`], parsed only where it would differ from
    /// `ast`.
    ///
    /// comrak begins an autolink at a `://`, a `www.` or an `@`, and only
    /// where the inline parser is reading text, so a document whose text nodes
    /// hold none of the three parses the same either way.
    ///
    /// `autolink_ast_is_ast_only_when_the_trees_agree` is what holds that: it
    /// renders both parses and fails if a document handed back as its own
    /// answer would have differed.
    fn parse_with_autolink(
        arena: &'a Arena<'a>,
        text: &str,
        options: &Options,
        ast: &'a AstNode<'a>,
    ) -> &'a AstNode<'a> {
        let possible = ast.descendants().any(|node| {
            let NodeValue::Text(literal) = &node.data.borrow().value else {
                return false;
            };

            literal.contains("://") || literal.contains("www.") || literal.contains('@')
        });

        if !possible {
            return ast;
        }

        // Cloned rather than taken by `&mut`, which would leave the extension
        // on in the caller's own options for whatever it parses next.
        let mut options = options.clone();
        options.extension.autolink = true;
        parse_document(arena, text, &options)
    }

    #[inline]
    pub fn open(arena: &'a Arena<'a>, path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path).into_diagnostic()?;
        Self::new(arena, path.to_path_buf(), text)
    }

    /// The text `position` describes with the escapes in it masked out, and the
    /// column it starts at.
    ///
    /// An escaped marker is not a marker, and against the literal it cannot be
    /// told from one: `CommonMark` resolves `\*` before the literal is built,
    /// so a rule searching for emphasis reads the marker the author escaped to
    /// keep. Searching the line instead is not enough on its own — a marker is
    /// escaped by the byte *before* it, and only some of the places a search
    /// can find one have something before them to look at — so the escapes are
    /// taken out of the search rather than guarded against inside it.
    ///
    /// Each is replaced by as many bytes as it was written with, so every
    /// column the search reports is still the column the byte is at, and by a
    /// letter, which a search for markers and the whitespace around them can
    /// only read as text. `\\*` is an escaped backslash and then a marker, and
    /// comes back as one: the run is walked rather than the pairs matched, the
    /// same as everywhere else here.
    ///
    /// Where the line is not the literal's source, `line_text` says so and the
    /// literal answers for itself — with its escapes already resolved, and
    /// nothing on it to mask.
    #[inline]
    #[must_use]
    pub fn written_text_without_escapes<'t>(
        &'t self,
        position: Sourcepos,
        literal: &'t str,
    ) -> (Cow<'t, str>, usize) {
        self.source_text_without_escapes(position, literal)
            .unwrap_or((Cow::Borrowed(literal), position.start.column))
    }

    /// [`Self::written_text_without_escapes`] where the line reads back as the
    /// literal's source, and `None` where it does not, so that a caller can
    /// tell the line from the literal standing in for it.
    #[inline]
    #[must_use]
    pub fn source_text_without_escapes(
        &self,
        position: Sourcepos,
        literal: &str,
    ) -> Option<(Cow<'_, str>, usize)> {
        self.line_text(position, literal)
            .map(|(text, column)| (Self::without_escapes(text), column))
    }

    /// The line `position` was written on, sliced to the columns it covers, and
    /// the column that slice starts at.
    ///
    /// `None` means the line is not the source `literal` was built from, which
    /// is checked rather than assumed. One thing is known to fail it: a
    /// character reference is resolved into the literal the way an escape is,
    /// and naming the character `&amp;` stands for takes the whole HTML5 table,
    /// so a node holding one does not read back.
    ///
    /// A position naming two lines, or columns its line does not have, has no
    /// slice to answer with at all.
    ///
    /// A caller that answers with the literal instead is measuring what the
    /// rules measured before any of this: offsets counted off a string the
    /// escapes are already out of, added to the column comrak reported. It is
    /// the wrong answer for an offset past a reference or an escape, and it is
    /// the only one left where this cannot read the line.
    fn line_text<'t>(&'t self, position: Sourcepos, literal: &str) -> Option<(&'t str, usize)> {
        if position.start.line != position.end.line {
            return None;
        }

        // A line and a column are counted from one, and an index from zero, so
        // a position that starts at either's zero indexes nothing at all.
        let index = position.start.line.checked_sub(1)?;
        let mut start = position.start.column.checked_sub(1)?;
        let line = self.lines.get(index)?;

        // comrak measures a node from the byte its literal begins with, and a
        // byte written escaped is a column further along than the escape that
        // wrote it. The backslash is the node's own — nothing else can end on
        // one, an inline ending in a backtick, a bracket, a marker or a `>` —
        // and without it the slice is the literal's twin rather than its
        // source: the escapes in the rest of it are read one byte early, and
        // the escape at the start is not there to be read at all.
        if start > 0 && line.as_bytes().get(start - 1) == Some(&b'\\') {
            start -= 1;
        }

        let text = line.get(start..position.end.column)?;

        Self::is_source_of(text, literal).then_some((text, start + 1))
    }

    /// `written` with the escapes in it masked out, a byte for a byte.
    ///
    /// The byte the escape guards goes with the backslash: a marker is what
    /// there is to hide, and it is the guarded byte that is one.
    fn without_escapes(written: &str) -> Cow<'_, str> {
        // Nothing to take out, and nothing to allocate for. Most text is this.
        if !written.contains('\\') {
            return Cow::Borrowed(written);
        }

        let mut masked = String::with_capacity(written.len());
        let mut chars = written.chars().peekable();

        while let Some(char) = chars.next() {
            match chars.peek() {
                Some(&next) if char == '\\' && next.is_ascii_punctuation() => {
                    chars.next();

                    // Two bytes for the two the escape was written with, so an
                    // offset past this one is still the column it was at.
                    masked.push_str("xx");
                }
                _ => masked.push(char),
            }
        }

        Cow::Owned(masked)
    }

    /// Whether `CommonMark` built `literal` out of `written`.
    ///
    /// The escapes are the difference between the two that this knows about:
    /// the backslash of a `\<punctuation>` is not in the literal, and the byte
    /// it guards stands there for the pair. Everything else has to be equal,
    /// byte for byte and to the same length, so text from some other part of
    /// the document is not taken for this node's.
    ///
    /// A backslash that is itself escaped does not start an escape, and does
    /// not need saying so: `\\|` is walked as `\\` and then `|`, which is the
    /// pair `CommonMark` resolves it to.
    fn is_source_of(written: &str, literal: &str) -> bool {
        // Resolving an escape takes a byte off, and nothing `CommonMark` does
        // to a text node puts one back, so two of the same length had no escape
        // between them and have to be the same bytes. That is nearly every node
        // in a document, and comparing the two whole is cheaper than walking
        // them a byte at a time.
        if written.len() == literal.len() {
            return written == literal;
        }

        let mut literal = literal.bytes();
        let mut written = written.bytes().peekable();

        while let Some(byte) = written.next() {
            // The backslash of an escape is not in the literal, where the byte
            // it guards stands for the pair.
            let byte = match written.peek() {
                Some(&next) if byte == b'\\' && next.is_ascii_punctuation() => {
                    written.next();
                    next
                }
                _ => byte,
            };

            if literal.next() != Some(byte) {
                return false;
            }
        }

        literal.next().is_none()
    }

    #[inline]
    #[must_use]
    pub fn front_matter(&self) -> Option<String> {
        if let Some(node) = self.ast.first_child()
            && let NodeValue::FrontMatter(front_matter) = &node.data.borrow().value
        {
            return Some(front_matter.clone());
        }

        None
    }
}

#[cfg(test)]
mod tests {
    use core::ptr;

    use comrak::format_html;
    use indoc::indoc;
    use pretty_assertions::assert_eq;

    use super::*;

    // The arena has no `Debug` and the derive could not reach through it, so
    // this one is written out and is code like any other.
    #[test]
    fn debug_names_the_document() -> Result<()> {
        let arena = Arena::new();
        let path = Path::new("test.md").to_path_buf();
        let doc = Document::new(&arena, path, "x http://www.example.com/ y".to_owned())?;
        let debug = format!("{doc:?}");
        assert!(debug.starts_with("Document {"), "{debug}");
        assert!(debug.contains("test.md"), "{debug}");

        // The arena is what the `..` stands for.
        assert!(debug.ends_with(".. }"), "{debug}");
        Ok(())
    }

    #[test]
    fn open() {
        let arena = Arena::new();
        let path = Path::new("README.md");
        assert!(Document::open(&arena, path).is_ok());
    }

    #[test]
    fn lines_follow_commonmark_endings() -> Result<()> {
        let cases: &[(&str, &[&str])] = &[
            ("", &[]),
            ("\r", &[""]),
            ("\r\r", &["", ""]),
            ("\r\n", &[""]),
            ("one\r\r\nlast\r", &["one", "", "last"]),
            ("one\r\ntwo\nthree\r四", &["one", "two", "three", "四"]),
        ];
        for &(text, lines) in cases {
            let arena = Arena::new();
            let doc = Document::new(&arena, PathBuf::from("test.md"), text.to_owned())?;
            assert_eq!(doc.lines.as_slice(), lines, "{text:?}");
            assert_eq!(doc.text, text);
        }
        Ok(())
    }

    // Handing `ast` back for a document the extension would have changed is
    // the failure MD034 reports nothing for and says nothing about, so it is
    // asserted: both parses are rendered, and a document marked as its own
    // answer has to render the same either way.
    //
    // The second column is recorded rather than asserted. The other direction
    // is cost and not correctness — a document parsed twice for nothing is
    // slow, not wrong.
    #[test]
    fn autolink_ast_is_ast_only_when_the_trees_agree() -> Result<()> {
        let texts = [
            ("see http://www.example.com/ now", false),
            ("see <http://www.example.com/> now", false),
            ("see [x](http://www.example.com/) now", true),
            ("see [http://www.example.com/](y) now", false),
            ("see [a [b] http://www.example.com/](y) now", false),
            ("see [[a] http://www.example.com/](y) now", false),
            ("see [a ![b](i.png) http://www.example.com/](y) now", false),
            ("see ![http://www.example.com/](y.png) now", false),
            ("see [http://www.example.com/] now", false),
            ("see [x] now\n\n[x]: http://www.example.com/", true),
            ("see `http://www.example.com/` now", true),
            ("    http://www.example.com/", true),
            ("```\nhttp://www.example.com/\n```", true),
            ("see <a href=\"http://www.example.com/\">x</a> now", true),
            ("see <div>http://www.example.com/</div> now", false),
            ("see www.example.com now", false),
            ("see foo@example.com now", false),
            ("see mailto:foo@example.com now", false),
            ("see xmpp:foo@example.com/bar now", false),
            ("see <foo@example.com> now", false),
            ("see [foo@example.com](y) now", false),
            (r"see http\://www.example.com/ now", false),
            ("see http://localhost/x now", false),
            ("see http://localhost:3000/admin now", false),
            (r"see http://ex\_ample.com/ now", false),
            (r"see http://ex\-ample.com/ now", false),
            ("see http:// now", false),
            ("see wwwexample now", true),
            ("see WWW.EXAMPLE.COM now", true),
            ("see HTTP://WWW.EXAMPLE.COM/ now", false),
            ("see a@ now", false),
            ("see nothing at all now", true),
            (
                "| a | b |\n| --- | --- |\n| http://www.example.com/ | c |",
                false,
            ),
            ("> http://www.example.com/", false),
            ("- http://www.example.com/", false),
            ("# http://www.example.com/", false),
            ("*http://www.example.com/*", false),
            ("see [x](y) and http://www.example.com/ now", false),
            (
                "see <http://a.example.com/> and http://b.example.com/ now",
                false,
            ),
        ];

        for (text, own_answer) in texts {
            let arena = Arena::new();
            let path = Path::new("test.md").to_path_buf();
            let doc = Document::new(&arena, path, text.to_owned())?;

            let mut options = doc.options.clone();
            let mut plain = String::new();
            format_html(doc.ast, &options, &mut plain).into_diagnostic()?;

            options.extension.autolink = true;
            let reference_arena = Arena::new();
            let reference = parse_document(&reference_arena, text, &options);
            let mut extended = String::new();
            format_html(reference, &options, &mut extended).into_diagnostic()?;

            assert_eq!(ptr::eq(doc.ast, doc.autolink_ast()), own_answer, "{text:?}");

            // The half that is correctness: what was handed back as its own
            // answer has to be a document the extension changes nothing about.
            if own_answer {
                assert_eq!(plain, extended, "{text:?}");
            }
        }

        Ok(())
    }

    #[test]
    fn front_matter_some() -> Result<()> {
        let front_matter = indoc! {"
            ---
            foo: bar
            ---

        "}
        .to_owned();
        let text = format!("{front_matter}text");
        let arena = Arena::new();
        let path = Path::new("test.md").to_path_buf();
        let doc = Document::new(&arena, path, text)?;
        assert_eq!(doc.front_matter(), Some(front_matter));
        Ok(())
    }

    #[test]
    fn front_matter_none() -> Result<()> {
        let text = "text".to_owned();
        let arena = Arena::new();
        let path = Path::new("test.md").to_path_buf();
        let doc = Document::new(&arena, path, text)?;
        assert_eq!(doc.front_matter(), None);
        Ok(())
    }

    // comrak unescapes a cell's `\|` before it parses the cell's inlines, so the
    // literal is not the line, but the columns are the line's.
    #[test]
    fn written_text_without_escapes_of_a_table_cell() -> Result<()> {
        let text = indoc! {r"
            | a | b |
            | --- | --- |
            | x\|y w | c |
        "}
        .to_owned();
        let arena = Arena::new();
        let path = Path::new("test.md").to_path_buf();
        let doc = Document::new(&arena, path, text)?;
        let actual = doc.written_text_without_escapes(Sourcepos::from((3, 3, 3, 8)), "x|y w");
        assert_eq!(actual, (Cow::Owned("xxxy w".to_owned()), 3));
        Ok(())
    }

    // comrak measures a node from the byte its literal begins with, and a byte
    // written escaped is a column further along than the escape that wrote it.
    // Without the backslash the slice is the literal's twin rather than its
    // source — here it is that byte for byte — and the escape at the start is
    // not there to be masked at all.
    #[test]
    fn written_text_without_escapes_of_a_line_beginning_with_an_escape() -> Result<()> {
        let text = r"\*x y".to_owned();
        let arena = Arena::new();
        let path = Path::new("test.md").to_path_buf();
        let doc = Document::new(&arena, path, text)?;

        // comrak reports 1:2 for a node beginning at the escaped marker, which
        // is written at columns 1 and 2.
        let actual = doc.written_text_without_escapes(Sourcepos::from((1, 2, 1, 5)), "*x y");
        assert_eq!(actual, (Cow::Owned("xxx y".to_owned()), 1));
        Ok(())
    }

    // A position that names two lines describes no slice of either, one
    // reaching past the end of its line describes none of it, and one starting
    // at a line or a column of zero indexes nothing at all. None of them is a
    // line to read, so the literal answers for itself.
    #[test]
    fn written_text_without_escapes_of_no_line() -> Result<()> {
        let text = "x y\nz w".to_owned();
        let arena = Arena::new();
        let path = Path::new("test.md").to_path_buf();
        let doc = Document::new(&arena, path, text)?;
        assert_eq!(
            doc.written_text_without_escapes(Sourcepos::from((1, 1, 2, 3)), "x y z w"),
            (Cow::Borrowed("x y z w"), 1)
        );
        assert_eq!(
            doc.written_text_without_escapes(Sourcepos::from((1, 1, 1, 4)), "x y"),
            (Cow::Borrowed("x y"), 1)
        );
        assert_eq!(
            doc.written_text_without_escapes(Sourcepos::from((3, 1, 3, 1)), "v"),
            (Cow::Borrowed("v"), 1)
        );
        assert_eq!(
            doc.written_text_without_escapes(Sourcepos::from((0, 0, 0, 0)), "x y"),
            (Cow::Borrowed("x y"), 0)
        );
        Ok(())
    }

    // A position can name a line the literal was not built from, as comrak's did
    // for the inlines after one that spans two lines before 1.0. Reading the
    // slice back as the literal's source is what tells the two apart, and the
    // literal answers where it is not.
    #[test]
    fn written_text_without_escapes_of_a_line_that_is_not_the_source() -> Result<()> {
        let text = indoc! {"
            a [b](
            https://www.example.com/) c
            will be used.
        "}
        .to_owned();
        let arena = Arena::new();
        let path = Path::new("test.md").to_path_buf();
        let doc = Document::new(&arena, path, text)?;
        assert_eq!(
            doc.written_text_without_escapes(Sourcepos::from((2, 1, 2, 13)), "will be used."),
            (Cow::Borrowed("will be used."), 1)
        );
        Ok(())
    }

    // The escapes are masked a byte for a byte, so a marker the author escaped
    // is not one the search can find and every column past it is still where it
    // was. `\\*` is an escaped backslash and then a marker, and the marker
    // comes back.
    #[test]
    fn written_text_without_escapes_of_a_line() -> Result<()> {
        let text = r"x \* y \\* z".to_owned();
        let arena = Arena::new();
        let path = Path::new("test.md").to_path_buf();
        let doc = Document::new(&arena, path, text)?;
        let actual =
            doc.written_text_without_escapes(Sourcepos::from((1, 1, 1, 12)), r"x * y \* z");

        // `Cow` compares what it holds and not which of the two it is, so the
        // masking is asked for by name as well as by what it produced.
        assert!(matches!(actual.0, Cow::Owned(_)));
        assert_eq!(actual, (Cow::Owned("x xx y xx* z".to_owned()), 1));
        Ok(())
    }

    // A line with no escape on it is masked into nothing, and is answered with
    // as it stands.
    #[test]
    fn written_text_without_escapes_of_a_line_without_one() -> Result<()> {
        let text = "x ** b ** y".to_owned();
        let arena = Arena::new();
        let path = Path::new("test.md").to_path_buf();
        let doc = Document::new(&arena, path, text)?;
        let actual =
            doc.written_text_without_escapes(Sourcepos::from((1, 1, 1, 11)), "x ** b ** y");

        // Borrowed, so the line was answered with as it stands rather than
        // copied to take nothing out of.
        assert!(matches!(actual.0, Cow::Borrowed(_)));
        assert_eq!(actual, (Cow::Borrowed("x ** b ** y"), 1));
        Ok(())
    }

    // The literal has its escapes resolved already, and a backslash still in it
    // was written as an escaped one — `\*` there is a backslash and a marker,
    // and masking it would take a marker the document has out of the search.
    #[test]
    fn written_text_without_escapes_of_a_literal() -> Result<()> {
        let text = r"a &amp; b \\* c".to_owned();
        let arena = Arena::new();
        let path = Path::new("test.md").to_path_buf();
        let doc = Document::new(&arena, path, text)?;
        let actual =
            doc.written_text_without_escapes(Sourcepos::from((1, 1, 1, 15)), r"a & b \* c");

        // Borrowed, and the literal's own: nothing was masked out of it.
        assert!(matches!(actual.0, Cow::Borrowed(_)));
        assert_eq!(actual, (Cow::Borrowed(r"a & b \* c"), 1));
        Ok(())
    }

    #[test]
    fn front_matter_empty() -> Result<()> {
        let text = String::new();
        let arena = Arena::new();
        let path = Path::new("test.md").to_path_buf();
        let doc = Document::new(&arena, path, text)?;
        assert_eq!(doc.front_matter(), None);
        Ok(())
    }
}

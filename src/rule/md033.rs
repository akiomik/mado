use std::path::Path;

use comrak::nodes::{NodeValue, Sourcepos};
use miette::Result;
use scraper::Html;

use crate::{Document, violation::Violation};

use super::{Metadata, RuleLike, Tag};

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct MD033 {
    allowed_elements: Vec<String>,
}

impl MD033 {
    const METADATA: Metadata = Metadata {
        name: "MD033",
        description: "Inline HTML",
        tags: &[Tag::Html],
        aliases: &["no-inline-html"],
    };

    pub const DEFAULT_ALLOWED_ELEMENTS: Vec<String> = vec![];

    #[inline]
    #[must_use]
    pub fn new(allowed_elements: &[String]) -> Self {
        Self {
            allowed_elements: allowed_elements.to_vec(),
        }
    }

    fn check_html(
        &self,
        html: &str,
        path: &Path,
        position: &Sourcepos,
        violations: &mut Vec<Violation>,
    ) {
        // NOTE: `Html::parse_fragment` automatically adds `<html>` as the root element,
        //        so we need to check if `<html>` is allowed as a string
        if html.starts_with("<html") && !self.allowed_elements.contains(&"html".to_owned()) {
            let violation = self.to_violation(path.to_path_buf(), *position);
            violations.push(violation);
            return;
        }

        let fragment = Html::parse_fragment(html);
        for element in fragment.root_element().descendent_elements() {
            let name = element.value().name();
            let is_allowed = self.allowed_elements.contains(&name.to_owned());

            // NOTE: Skip <html> root
            if !is_allowed && name != "html" {
                let violation = self.to_violation(path.to_path_buf(), *position);
                violations.push(violation);
                break;
            }
        }
    }
}

impl Default for MD033 {
    #[inline]
    fn default() -> Self {
        Self {
            allowed_elements: Self::DEFAULT_ALLOWED_ELEMENTS,
        }
    }
}

impl RuleLike for MD033 {
    #[inline]
    fn metadata(&self) -> &'static Metadata {
        &Self::METADATA
    }

    #[inline]
    fn check(&self, doc: &Document) -> Result<Vec<Violation>> {
        let mut violations = vec![];

        for node in doc.ast.descendants() {
            match &node.data.borrow().value {
                NodeValue::HtmlInline(html) => {
                    let position = node.data.borrow().sourcepos;
                    self.check_html(html, &doc.path, &position, &mut violations);
                }
                NodeValue::HtmlBlock(html) => {
                    // NOTE: Skip non-html elements (e.g. comments)
                    //       See https://spec.commonmark.org/0.31.2/#html-blocks
                    if (2..=5).contains(&html.block_type) {
                        continue;
                    }

                    let position = node.data.borrow().sourcepos;
                    self.check_html(&html.literal, &doc.path, &position, &mut violations);
                }
                _ => {}
            }
        }

        Ok(violations)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use comrak::{Arena, nodes::Sourcepos};
    use indoc::indoc;
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn check_errors() -> Result<()> {
        let text = "<h1>Inline HTML header</h1>".to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path.clone(), text)?;
        let rule = MD033::default();
        let actual = rule.check(&doc)?;
        let expected = vec![rule.to_violation(path, Sourcepos::from((1, 1, 1, 27)))];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_errors_nested() -> Result<()> {
        let text = r##"<h1><a href="#">Inline HTML header</a></h1>"##.to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path.clone(), text)?;
        let rule = MD033::default();
        let actual = rule.check(&doc)?;
        let expected = vec![rule.to_violation(path, Sourcepos::from((1, 1, 1, 43)))];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_errors_with_allowed_tag() -> Result<()> {
        let text = "<p>h1</p>".to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path.clone(), text)?;
        let rule = MD033::new(&["h1".to_owned()]);
        let actual = rule.check(&doc)?;
        let expected = vec![rule.to_violation(path, Sourcepos::from((1, 1, 1, 9)))];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_errors_with_allowed_tag2() -> Result<()> {
        let text = "<pre>text</pre>".to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path.clone(), text)?;
        let rule = MD033::new(&["p".to_owned()]);
        let actual = rule.check(&doc)?;
        let expected = vec![rule.to_violation(path, Sourcepos::from((1, 1, 1, 15)))];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_errors_with_html() -> Result<()> {
        let text = "<html>text</html>".to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path.clone(), text)?;
        let rule = MD033::default();
        let actual = rule.check(&doc)?;
        let expected = vec![rule.to_violation(path, Sourcepos::from((1, 1, 1, 17)))];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_errors_with_br() -> Result<()> {
        let text = indoc! {"
            Some text<br>
            Some more text
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path.clone(), text)?;
        let rule = MD033::default();
        let actual = rule.check(&doc)?;
        let expected = vec![rule.to_violation(path, Sourcepos::from((1, 10, 1, 13)))];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_no_errors() -> Result<()> {
        let text = "# Markdown header".to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path, text)?;
        let rule = MD033::default();
        let actual = rule.check(&doc)?;
        let expected = vec![];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_no_errors_with_allowed_tag() -> Result<()> {
        let text = "<h1>Inline HTML header</h1>".to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path, text)?;
        let rule = MD033::new(&["h1".to_owned()]);
        let actual = rule.check(&doc)?;
        let expected = vec![];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_no_errors_with_comment() -> Result<()> {
        let text = "<!-- html comment -->".to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path, text)?;
        let rule = MD033::default();
        let actual = rule.check(&doc)?;
        let expected = vec![];
        assert_eq!(actual, expected);
        Ok(())
    }

    // comrak unescapes a table cell before parsing its inlines, so the columns
    // it reports from inside one are short a byte for every `\|` written before
    // them. The `<br>` here is at column 8, not the 7 comrak has it at.
    #[test]
    fn check_errors_with_escaped_pipe_in_table() -> Result<()> {
        let text = indoc! {r"
            | a | b |
            | --- | --- |
            | x\|y <br> | c |
            | x\|y\|z <br> | c |
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path.clone(), text)?;
        let rule = MD033::default();
        let actual = rule.check(&doc)?;
        let expected = vec![
            rule.to_violation(path.clone(), Sourcepos::from((3, 8, 3, 11))),
            rule.to_violation(path, Sourcepos::from((4, 11, 4, 14))),
        ];
        assert_eq!(actual, expected);
        Ok(())
    }

    // comrak leaves no node for the definition, and the paragraph starts on the
    // line after it.
    #[test]
    fn check_errors_after_link_reference_definition() -> Result<()> {
        let text = indoc! {"
            [a]: http://www.example.com/
            see <b>x
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path.clone(), text)?;
        let rule = MD033::default();
        let actual = rule.check(&doc)?;
        let expected = vec![rule.to_violation(path, Sourcepos::from((2, 5, 2, 7)))];
        assert_eq!(actual, expected);
        Ok(())
    }

    // The title is on a line of its own, and the indentation is not the
    // paragraph's.
    #[test]
    fn check_errors_after_wrapped_link_reference_definition() -> Result<()> {
        let text = indoc! {"
            [a]: http://www.example.com/
              'title'
              see <b>x
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path.clone(), text)?;
        let rule = MD033::default();
        let actual = rule.check(&doc)?;
        let expected = vec![rule.to_violation(path, Sourcepos::from((3, 7, 3, 9)))];
        assert_eq!(actual, expected);
        Ok(())
    }

    // Without the footnote extension, a definition like this one is a link
    // reference definition.
    #[test]
    fn check_errors_after_footnote_definition() -> Result<()> {
        let text = indoc! {"
            [^1]: note
            see <b>x
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path.clone(), text)?;
        let rule = MD033::default();
        let actual = rule.check(&doc)?;
        let expected = vec![rule.to_violation(path, Sourcepos::from((2, 5, 2, 7)))];
        assert_eq!(actual, expected);
        Ok(())
    }
}

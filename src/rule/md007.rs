use comrak::nodes::{AstNode, ListType, NodeValue};
use miette::Result;

use crate::{Document, violation::Violation};

use super::{Metadata, RuleLike, Tag};

/// Unordered list indentation.
///
/// - A bullet with a bullet above it passes `indent` columns in from the marker
///   of the nearest one. Where the content of the item holding the list starts
///   past that, it passes at that content: further left it would not be nested.
/// - A bullet with only ordered items above it is not measured, as in mdl.
/// - Any other bullet passes when its `marker_offset` is 0 or `indent`.
///
/// The bullets above are looked for up to the first block that is not a list,
/// such as a block quote. Columns are comrak's, with tabs expanded:
/// `marker_offset` counts from the start of the container's content, and
/// `padding` from the item's own marker.
///
/// `CommonMark` reads a marker four or more columns past the content as text or
/// code, so an `indent` of 6 or more leaves a bullet under `* a` no place to pass.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct MD007 {
    indent: usize,
}

impl MD007 {
    const METADATA: Metadata = Metadata {
        name: "MD007",
        description: "Unordered list indentation",
        tags: &[Tag::Bullet, Tag::Ul, Tag::Indentation],
        aliases: &["ul-indent"],
    };

    pub const DEFAULT_INDENT: usize = 4;

    #[inline]
    #[must_use]
    pub const fn new(indent: usize) -> Self {
        Self { indent }
    }

    /// What the items above a bullet ask of its `marker_offset`.
    fn nested_offset<'a>(&self, item_node: &'a AstNode<'a>) -> Nesting {
        let mut nesting = Nesting::Top;
        // From the marker of the item being looked at to the content that holds
        // the bullet's list.
        let mut width = 0;

        // The first ancestor is the bullet's own list.
        for node in item_node.ancestors().skip(2) {
            match &node.data.borrow().value {
                NodeValue::Item(parent) => {
                    width += parent.padding;
                    if parent.list_type == ListType::Bullet {
                        return Nesting::Bullet(self.indent.saturating_sub(width));
                    }
                    nesting = Nesting::Ordered;
                    width += parent.marker_offset;
                }
                NodeValue::List(_) => {}
                _ => break,
            }
        }

        nesting
    }
}

/// What holds the list a bullet is in.
enum Nesting {
    /// A bullet, directly or through ordered items, and the `marker_offset` it
    /// asks for.
    Bullet(usize),
    /// Ordered items only.
    Ordered,
    /// No list item.
    Top,
}

impl Default for MD007 {
    #[inline]
    fn default() -> Self {
        Self {
            indent: Self::DEFAULT_INDENT,
        }
    }
}

impl RuleLike for MD007 {
    #[inline]
    fn metadata(&self) -> &'static Metadata {
        &Self::METADATA
    }

    #[inline]
    fn check(&self, doc: &Document) -> Result<Vec<Violation>> {
        let mut violations = vec![];

        for node in doc.ast.descendants() {
            let data = node.data.borrow();
            if let NodeValue::Item(item) = &data.value
                && item.list_type == ListType::Bullet
            {
                let is_misindented = match self.nested_offset(node) {
                    Nesting::Bullet(offset) => item.marker_offset != offset,
                    Nesting::Ordered => false,
                    Nesting::Top => item.marker_offset != 0 && item.marker_offset != self.indent,
                };

                if is_misindented {
                    let violation = self.to_violation(doc.path.clone(), data.sourcepos);
                    violations.push(violation);
                }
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
    use crate::rule::MD005;

    #[test]
    fn check_errors() -> Result<()> {
        let text = indoc! {"
            * List item
               * Nested list item indented by 3 spaces
                   * More nested list item indented by 4 spaces
            * List item
               * Nested list item indented by 3 spaces
                   * More nested list item indented by 4 spaces
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path.clone(), text)?;
        let rule = MD007::default();
        let actual = rule.check(&doc)?;
        let expected = vec![
            rule.to_violation(path.clone(), Sourcepos::from((2, 4, 3, 51))),
            rule.to_violation(path, Sourcepos::from((5, 4, 6, 51))),
        ];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_errors_for_multiple_indentation() -> Result<()> {
        let text = indoc! {"
            * List item
                * Nested list item indented by 4 spaces
                    * More nested list item indented by 4 spaces
            * List item
                * Nested list item indented by 4 spaces
                    * More nested list item indented by 4 spaces
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path.clone(), text)?;
        let rule = MD007::new(2);
        let actual = rule.check(&doc)?;
        let expected = vec![
            rule.to_violation(path.clone(), Sourcepos::from((2, 5, 3, 52))),
            rule.to_violation(path.clone(), Sourcepos::from((3, 9, 3, 52))),
            rule.to_violation(path.clone(), Sourcepos::from((5, 5, 6, 52))),
            rule.to_violation(path, Sourcepos::from((6, 9, 6, 52))),
        ];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_errors_with_ol() -> Result<()> {
        let text = indoc! {"
            * List item
               1. Nested list item indented by 3 spaces
                   * More nested list item indented by 4 spaces
            * List item
               1. Nested list item indented by 3 spaces
                   * More nested list item indented by 4 spaces
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path.clone(), text)?;
        let rule = MD007::default();
        let actual = rule.check(&doc)?;
        let expected = vec![
            rule.to_violation(path.clone(), Sourcepos::from((3, 8, 3, 51))),
            rule.to_violation(path, Sourcepos::from((6, 8, 6, 51))),
        ];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_no_errors() -> Result<()> {
        let text = indoc! {"
            * List item
                * Nested list item indented by 4 spaces
                    * More nested list item indented by 4 spaces
            * List Item
                * Nested list item indented by 4 spaces
                    * More nested list item indented by 4 spaces
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path, text)?;
        let rule = MD007::default();
        let actual = rule.check(&doc)?;
        let expected = vec![];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_no_errors_ol() -> Result<()> {
        let text = indoc! {"
            * List item
               1. Nested list item indented by 3 spaces
            * List Item
               1. Nested list item indented by 3 spaces
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path, text)?;
        let rule = MD007::default();
        let actual = rule.check(&doc)?;
        let expected = vec![];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_no_errors_with_blockquote() -> Result<()> {
        let text = indoc! {"
            * List
            > * List in blockquote
            >* List in blockquote
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path, text)?;
        let rule = MD007::default();
        let actual = rule.check(&doc)?;
        let expected = vec![];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_no_errors_with_nested_blockquote() -> Result<()> {
        let text = indoc! {"
            > > * List
            > >     * Nested list
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path, text)?;
        let rule = MD007::default();
        let actual = rule.check(&doc)?;
        let expected = vec![];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_errors_with_blockquote() -> Result<()> {
        let text = indoc! {"
            > * List
            >    * Nested list indented by 3 spaces
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path.clone(), text)?;
        let rule = MD007::default();
        let actual = rule.check(&doc)?;
        let expected = vec![rule.to_violation(path, Sourcepos::from((2, 6, 2, 39)))];
        assert_eq!(actual, expected);
        Ok(())
    }

    // Each case is a document, `indent`, and where MD007 reports, as (line, column).
    #[test]
    fn check_cases() -> Result<()> {
        type Case = (&'static str, usize, &'static [(usize, usize)]);
        let cases: &[Case] = &[
            // Nested under a bullet
            ("* a\n    * b\n", 4, &[]),
            ("* a\n   * b\n", 4, &[(2, 4)]),
            ("* a\n     * b\n", 4, &[(2, 6)]),
            ("* a\n  * b\n", 2, &[]),
            ("*   a\n    * b\n", 4, &[]),
            ("* a\n    * b\n        * c\n        * d\n    * e\n", 4, &[]),
            ("* a\n  text\n    * b\n\n      text\n        * c\n", 4, &[]),
            (" * a\n    * b\n    * c\n", 4, &[(1, 2), (2, 5), (3, 5)]),
            (" * a\n     * b\n", 4, &[(1, 2)]),
            ("*\n    * b\n", 4, &[]),
            ("*     code\n    * b\n", 4, &[]),
            // Nested under a bullet whose content starts past `indent`
            ("-   a\n    - b\n", 2, &[]),
            ("-   a\n     - b\n", 2, &[(2, 6)]),
            // Nested under an ordered item
            ("1. a\n   * b\n", 4, &[]),
            ("1. a\n    * b\n", 4, &[]),
            ("1. a\n     * b\n", 4, &[]),
            ("100. a\n     * b\n", 4, &[]),
            // Nested under a bullet through an ordered item
            ("* a\n  1. b\n     * c\n", 4, &[]),
            ("* a\n  1. b\n      * c\n", 4, &[(3, 7)]),
            ("* a\n  1. b\n     * c\n", 6, &[(3, 6)]),
            ("* a\n  1. b\n      * c\n", 6, &[]),
            ("* a\n  > 1. b\n  >    * c\n", 4, &[]),
            // A bullet below that is measured from its own parent
            ("1. a\n   * b\n       * c\n", 4, &[]),
            ("1. a\n   * b\n     * c\n", 4, &[(3, 6)]),
            // Tabs
            ("* a\n\t* b\n\t\t* c\n\t* d\n", 4, &[]),
            ("* a\n\t * b\n", 4, &[(2, 3)]),
            ("*\ta\n    * b\n", 4, &[]),
            ("* a\n\t* b\n", 2, &[(2, 2)]),
            // Top level
            (" * a\n", 4, &[(1, 2)]),
            ("  * a\n", 2, &[]),
            ("  * a\n* b\n", 2, &[]),
            (" 1. a\n  * b\n", 2, &[]),
            // Blockquotes
            (
                "> * a\n>     * b\n>         * c\n>         * d\n>     * e\n",
                4,
                &[],
            ),
            (">\t* a\n", 4, &[(1, 3)]),
            ("* a\n  > * b\n  >   * c\n", 4, &[(3, 7)]),
            ("> * a\n>\t  * b\n", 4, &[]),
            // Each line's content starts after its own `>` prefix
            (">* a\n>    * b\n", 4, &[(2, 6)]),
        ];
        for &(text, indent, expected) in cases {
            let path = Path::new("test.md").to_path_buf();
            let arena = Arena::new();
            let doc = Document::new(&arena, path, text.to_owned())?;
            let actual: Vec<(usize, usize)> = MD007::new(indent)
                .check(&doc)?
                .iter()
                .map(|violation| {
                    let start = violation.position().start;
                    (start.line, start.column)
                })
                .collect();
            assert_eq!(actual, expected, "{text:?} with indent {indent}");
        }
        Ok(())
    }

    // MD007 asks the items of a nested list for one column, so MD005 has nothing
    // to report in a document that MD007 passes.
    #[test]
    fn check_md005_agrees() -> Result<()> {
        let cases = [
            ("* a\n    * b\n    * c\n* d\n    * e\n", 4),
            ("9. a\n   * b\n   * c\n10. d\n    * e\n    * f\n", 4),
            ("* a\n\n  9. b\n     * c\n  10. d\n      * e\n", 4),
            ("*   a\n    * b\n* c\n  * d\n", 2),
            ("1. a\n   * b\n- c\n  * d\n", 2),
        ];
        for (text, indent) in cases {
            let arena = Arena::new();
            let path = Path::new("test.md").to_path_buf();
            let doc = Document::new(&arena, path, text.to_owned())?;
            assert_eq!(MD007::new(indent).check(&doc)?, vec![], "MD007 on {text:?}");
            assert_eq!(MD005::new().check(&doc)?, vec![], "MD005 on {text:?}");
        }
        Ok(())
    }
}

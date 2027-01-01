use comrak::nodes::{ListType, NodeValue};
use miette::Result;
use rustc_hash::FxHashMap;

use crate::{Document, violation::Violation};

use super::{Metadata, RuleLike, Tag};

/// Inconsistent indentation for list items at the same level.
///
/// - The items of one list start in the same column.
/// - So do lists of the same kind that are equally deep, where the content of
///   the items that hold them starts in the same column.
/// - Bullet lists with a bullet above are not compared with each other. MD007
///   says where each of them starts.
///
/// Columns count from the content of the block that holds the outermost list,
/// such as a block quote, and lists in different blocks are not compared.
///
/// mdl compares all lists of the same kind that are equally deep. A nested list
/// cannot start before the content of its item, so under markers of different
/// widths that can ask for a column the list cannot have, or one MD007 reports.
/// See `DESIGN.md`. mdl also reports nothing inside a block quote, because it
/// measures the whitespace at the start of the line.
#[derive(Default, Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct MD005;

impl MD005 {
    const METADATA: Metadata = Metadata {
        name: "MD005",
        description: "Inconsistent indentation for list items at the same level",
        tags: &[Tag::Bullet, Tag::Ul, Tag::Indentation],
        aliases: &["list-indent"],
    };

    #[inline]
    #[must_use]
    pub const fn new() -> Self {
        Self {}
    }
}

impl RuleLike for MD005 {
    #[inline]
    fn metadata(&self) -> &'static Metadata {
        &Self::METADATA
    }

    #[inline]
    fn check(&self, doc: &Document) -> Result<Vec<Violation>> {
        let mut violations = vec![];
        let mut first_columns = FxHashMap::default();
        let mut blocks = 0_usize;

        // Not recursive: deeply nested block quotes would overflow the call
        // stack (#484).
        let mut pending = vec![(doc.ast, Level::default(), false)];
        while let Some((node, level, has_bullet_above)) = pending.pop() {
            let inner = match &node.data.borrow().value {
                NodeValue::List(list) => {
                    let is_bullet = list.list_type == ListType::Bullet;
                    let mut own_column = None;
                    let first_column = if is_bullet && has_bullet_above {
                        &mut own_column
                    } else {
                        first_columns.entry((level, is_bullet)).or_default()
                    };

                    for item_node in node.children() {
                        let data = item_node.data.borrow();
                        if let NodeValue::Item(item) = &data.value {
                            let column = level.content_column + item.marker_offset;
                            if column != *first_column.get_or_insert(column) {
                                violations
                                    .push(self.to_violation(doc.path.clone(), data.sourcepos));
                            }
                        }
                    }

                    (level, has_bullet_above)
                }
                NodeValue::Item(item) => {
                    let inner_level = Level {
                        depth: level.depth + 1,
                        content_column: level.content_column + item.marker_offset + item.padding,
                        ..level
                    };
                    (
                        inner_level,
                        has_bullet_above || item.list_type == ListType::Bullet,
                    )
                }
                _ => {
                    blocks += 1;
                    let inner_level = Level {
                        block: blocks,
                        ..Level::default()
                    };
                    (inner_level, false)
                }
            };

            let children = node.reverse_children();
            pending.extend(children.map(|child| (child, inner.0, inner.1)));
        }

        Ok(violations)
    }
}

/// Where a list is.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Level {
    /// The block that holds the outermost list.
    block: usize,
    /// How many items the list is in.
    depth: usize,
    /// Where the content of the item that holds the list starts.
    content_column: usize,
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
        let text = indoc! {"
            * Item 1
                * Nested item 1
                * Nested item 2
               * A misaligned item
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path.clone(), text)?;
        let rule = MD005::new();
        let actual = rule.check(&doc)?;
        let expected = vec![rule.to_violation(path, Sourcepos::from((4, 4, 4, 22)))];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_errors_for_empty_item_text() -> Result<()> {
        let text = indoc! {"
            *
                *
                *
               *
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path.clone(), text)?;
        let rule = MD005::new();
        let actual = rule.check(&doc)?;
        let expected = vec![rule.to_violation(path, Sourcepos::from((4, 4, 4, 4)))];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_no_errors_for_sublists_of_different_lists() -> Result<()> {
        let text = indoc! {"
            * List 1
              * item 1
              * item 2

            Some text

            1. List 2
               1. item 3
               1. item 4
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path, text)?;
        let rule = MD005::new();
        let actual = rule.check(&doc)?;
        let expected = vec![];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_no_errors_for_list_after_text_in_item() -> Result<()> {
        let text = indoc! {"
            * List 1
              * Item 1
              * Item 2

            1. List 2
               Text in list
               * item 3
               * item 4
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path, text)?;
        let rule = MD005::new();
        let actual = rule.check(&doc)?;
        let expected = vec![];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_errors_in_blockquote() -> Result<()> {
        let text = indoc! {"
            > * Item 1
            >  * Item 2
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path.clone(), text)?;
        let rule = MD005::new();
        let actual = rule.check(&doc)?;
        let expected = vec![rule.to_violation(path, Sourcepos::from((2, 4, 2, 11)))];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_no_errors_for_blockquote_alongside_top_level_list() -> Result<()> {
        let text = indoc! {"
            * Item 1
            * Item 2

            > * Item 3
            > * Item 4
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path, text)?;
        let rule = MD005::new();
        let actual = rule.check(&doc)?;
        let expected = vec![];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_no_errors() -> Result<()> {
        let text = indoc! {"
            * Item 1
                * Nested item 1
                * Nested item 2
                * Nested item 3
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path, text)?;
        let rule = MD005::new();
        let actual = rule.check(&doc)?;
        let expected = vec![];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_no_errors_for_lists() -> Result<()> {
        let text = indoc! {"
            * List 1
                * item 1
                * item 2

            Some text

            * List 2
                1. item 3
                2. item 4
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path, text)?;
        let rule = MD005::new();
        let actual = rule.check(&doc)?;
        let expected = vec![];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_no_errors_with_tab_indented_sibling() -> Result<()> {
        let text = indoc! {"
            * a
                * b
            \t* c
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path, text)?;
        let rule = MD005::new();
        let actual = rule.check(&doc)?;
        let expected = vec![];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_errors_with_tab_indentation() -> Result<()> {
        let text = indoc! {"
            * a
               * b
            \t* c
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path.clone(), text)?;
        let rule = MD005::new();
        let actual = rule.check(&doc)?;
        let expected = vec![rule.to_violation(path, Sourcepos::from((3, 2, 3, 4)))];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_no_errors_with_blockquote_marker_spacing() -> Result<()> {
        let text = indoc! {"
            > * a
            >* b
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path, text)?;
        let rule = MD005::new();
        let actual = rule.check(&doc)?;
        let expected = vec![];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_errors_with_tab_after_blockquote_marker() -> Result<()> {
        let text = indoc! {"
            >\t* a
            > * b
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path.clone(), text)?;
        let rule = MD005::new();
        let actual = rule.check(&doc)?;
        let expected = vec![rule.to_violation(path, Sourcepos::from((2, 3, 2, 5)))];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_no_errors_with_bom() -> Result<()> {
        let text = indoc! {"
            \u{feff}* a
            * b
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path, text)?;
        let rule = MD005::new();
        let actual = rule.check(&doc)?;
        let expected = vec![];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_no_errors_in_deep_nesting() -> Result<()> {
        let text = indoc! {"
            * a
              * b
                * c
            * d
               * e
                 * f
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path, text)?;
        let rule = MD005::new();
        let actual = rule.check(&doc)?;
        let expected = vec![];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_no_errors_with_tab_after_marker() -> Result<()> {
        let text = indoc! {"
            *\ta
            \t* b
            * c
                * d
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path, text)?;
        let rule = MD005::new();
        let actual = rule.check(&doc)?;
        let expected = vec![];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_no_errors_for_sublists_under_parents_of_different_widths() -> Result<()> {
        let text = indoc! {"
            9. a
               * b
            10. c
                * d
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path, text)?;
        let rule = MD005::new();
        let actual = rule.check(&doc)?;
        let expected = vec![];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_errors_across_blank_line() -> Result<()> {
        let text = indoc! {"
            * a

             * b
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path.clone(), text)?;
        let rule = MD005::new();
        let actual = rule.check(&doc)?;
        let expected = vec![rule.to_violation(path, Sourcepos::from((3, 2, 3, 4)))];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_errors_against_first_item() -> Result<()> {
        let text = indoc! {"
             1. a
            1. b
            1. c
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path.clone(), text)?;
        let rule = MD005::new();
        let actual = rule.check(&doc)?;
        let expected = vec![
            rule.to_violation(path.clone(), Sourcepos::from((2, 1, 2, 4))),
            rule.to_violation(path, Sourcepos::from((3, 1, 3, 4))),
        ];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_errors_for_lists_with_different_markers() -> Result<()> {
        let text = indoc! {"
             * a
            - b
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path.clone(), text)?;
        let rule = MD005::new();
        let actual = rule.check(&doc)?;
        let expected = vec![rule.to_violation(path, Sourcepos::from((2, 1, 2, 3)))];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_errors_for_ordered_sublists_of_different_lists() -> Result<()> {
        let text = indoc! {"
            * a
              1. b
            * c
               1. d
               1. e
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path.clone(), text)?;
        let rule = MD005::new();
        let actual = rule.check(&doc)?;
        let expected = vec![
            rule.to_violation(path.clone(), Sourcepos::from((4, 4, 4, 7))),
            rule.to_violation(path, Sourcepos::from((5, 4, 5, 7))),
        ];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_errors_for_bullet_sublists_of_one_ordered_item() -> Result<()> {
        let text = indoc! {"
            1. a
               - b

               para

                - c
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path.clone(), text)?;
        let rule = MD005::new();
        let actual = rule.check(&doc)?;
        let expected = vec![rule.to_violation(path, Sourcepos::from((6, 5, 6, 7)))];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_errors_for_lists_between_paragraphs() -> Result<()> {
        let text = indoc! {"
            1. a

            text

             1. b
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path.clone(), text)?;
        let rule = MD005::new();
        let actual = rule.check(&doc)?;
        let expected = vec![rule.to_violation(path, Sourcepos::from((5, 2, 5, 5)))];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_no_errors_for_ordered_sublists_under_parents_of_different_widths() -> Result<()> {
        let text = indoc! {"
            - a
              1. b

            text

            1. c
               1. d
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path, text)?;
        let rule = MD005::new();
        let actual = rule.check(&doc)?;
        let expected = vec![];
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn check_no_errors_for_lists_in_different_blockquotes() -> Result<()> {
        let text = indoc! {"
            > 1. a

            text

            >  1. b
        "}
        .to_owned();
        let path = Path::new("test.md").to_path_buf();
        let arena = Arena::new();
        let doc = Document::new(&arena, path, text)?;
        let rule = MD005::new();
        let actual = rule.check(&doc)?;
        let expected = vec![];
        assert_eq!(actual, expected);
        Ok(())
    }
}

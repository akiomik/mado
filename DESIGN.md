# Design

What mado is for, and how a question its rules leave open is settled.
The numbers are issues and pull requests where a point is discussed.

## Purpose

* mado is a command that lints Markdown. It implements the rules of
  [markdownlint](https://github.com/markdownlint/markdownlint) (`mdl`) and reads
  documents as CommonMark and GFM do.
* **It reports correctly.** While mado is maintained, a wrong report, a missed
  one and a crash are bugs. A bug that reaches a release is fixed in a prompt one.
* **It is fast.** A fast linter keeps CI short and spends less power and money.
* A good change is welcome from anyone.

## Not now

* Custom rules, a language server, automatic fixes, and rules `mdl` does not have.
* The `pub` items of the crate are not a library. They serve the binary and its
  tests, and change in any release. A release promises
  [what a user can observe](CONTRIBUTING.md#changelog).

This changes when real documents keep needing something that other tools and a
small script do not cover.

## How a rule decides

Where two of these disagree, the earlier one wins.

1. **There is a way to write it.** A rule may forbid a construct, as MD033 does
   HTML. Otherwise, whatever an author wants to say can be written so that no
   rule reports it, and no two rules rule out each other's answer
   (#402, #481, #485).
1. **The tree says what it is, the line says how it is written.** Whether text is
   a list, a link or code comes from comrak. Spaces and columns come from the
   line. What a code block or a code span owns is not indentation
   (#407, #418, #457, #459). Where comrak differs from CommonMark or GFM, the fix
   goes to comrak, and a test here pins the difference until then (#420, #421).
1. **What a rule means comes from `mdl`,** its documentation and its choices.
   What only follows from how it measures does not bind mado, such as counting a
   quote's `>` as text before a list. Where `mdl` is silent, silence is enough, and
   being stricter is a choice to make, not a bug to fix. The Node.js markdownlint
   is a second opinion (#366, #367, #368).
1. **What cannot be shown is not reported.** The gap is written down (#402).
1. **Rules that ask about the same thing ask it the same way,** and one question
   belongs to one rule (#485).

A difference from `mdl` is written next to the code with its reason. A report
names the line and column of the text as written (#403, #406).

## How mado is built

* **The simple version, with its limit written down,** rather than the exact one
  that needs machinery of its own (#346, #447).
* **A dependency's behaviour as it is.** What it cannot do is documented or asked
  for upstream, not rebuilt here (#346, #440).
* **The command line follows Unix conventions.**
* **A change to what is reported is measured** on real documents, against `mdl`
  and in time, before and after (#368, #418).

## Example: MD005 and MD007

| | Question | Measured from |
|---|---|---|
| MD005 | Do items that can share a column start in the same one? | The first of them |
| MD007 | Is a nested bullet the right step in? | The nearest bullet above it |

* Items can share a column in one list, and in lists of the same kind that are
  equally deep under parents whose content starts in the same column. MD005
  compares those, as `mdl` does.
* `mdl` also compares lists under parents of different widths, because it counts
  from the start of the line. That reports lists that start exactly where their
  parent's content does, so it does not bind mado (the third point).
* MD007 asks for `indent` past the bullet above, or for the start of the content
  the list is in where that is further. For two lists that can be two columns, and
  a rule that wants one leaves no way to write them (the first point). So MD005
  does not compare bullet lists that have a bullet above, which MD007 places (the
  fifth). It does compare ordered lists there, which MD007 does not.

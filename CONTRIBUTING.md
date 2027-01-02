# Contributing

Thanks for your interest in mado!

[DESIGN.md](DESIGN.md) says what mado is and how a question about a rule is
settled. Read it before changing what a rule reports.

## Development

The toolchain is pinned by `rust-toolchain.toml`, so a rustup installation picks
up the right version on its own. [just](https://github.com/casey/just) runs the
same checks CI does:

```console
just        # fmt, test and lint
just test
just lint
```

`just lint`, and so `just`, needs a C++ toolchain on the machine: it lints the
whole workspace, which reaches the fuzz target, and `libfuzzer-sys` compiles a
vendored libFuzzer before anything of mado's is looked at. A machine without one
fails inside that build rather than in anything the change touched. `just test`
does not need a C++ one, for the `false`s in `fuzz/Cargo.toml`, and neither does
CI's coverage job. CI's Clippy job installs `g++` on a runner that has none.

## Issues and pull requests

- Open an issue before writing a new rule, a new option, or a change to what an
  existing one is meant to do, so that it can be agreed on first. A pull request
  without one is still read, but it may not be merged.
- Anything else can come straight in as a pull request. A bug fix may change what
  mado reports; add a test that fails without the fix.

## Changing a configuration key's shape

`mado.toml` here is read by two mado binaries. `cargo test` runs the one built
from the branch over this repository, and the `Download` job in
`.github/workflows/ci-action.yml` runs the newest published release over it,
through the action and with the action's own default arguments. So the file has
to be readable by the release before this one as well as by the branch.

Adding a key is safe, and so is removing or renaming one: the release ignores
keys it does not know and gives absent ones their defaults. What it cannot read
is an existing key whose type has changed, or a value it has never heard of,
such as a variant added to an enum. It fails to load the file, and the job fails
before it lints anything.

A change of that kind therefore lands in two steps:

1. In the pull request that changes the key, take it out of `mado.toml`, and
   open an issue for putting it back. Nothing fails while the key is missing, so
   the second step has to be somewhere that is looked at rather than remembered.
   Say in the changelog what a configuration carrying the old spelling has to do.
   Run `mado check .` here with the key out before you settle on this: the
   repository lints with that key's default until it comes back, and for some of
   them that is a very different set of files.
1. After the release that carries the change is published, restore the key with
   its new spelling. Step 5 of [Releasing](#releasing) is where the rest of the
   after-the-release work lives, and this belongs in the same pull request.

The action's `version` input met the same constraint from the other side: it
defaults to the release it was published with, which does not exist yet at the
moment of a version bump, so the job names the newest published release instead.

## Changelog

`CHANGELOG.md` follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
A pull request that changes something a user can observe adds its entry under
`## [Unreleased]` in the same pull request, under `Added`, `Changed`, `Fixed`,
`Deprecated`, `Removed` or `Security`.

Observable means one of:

- what `mado check` reports — a new rule, a fixed false positive or negative, a
  changed default
- the command line or the configuration file
- how mado is installed or distributed
- the Markdown parser (`comrak`) version, which decides how documents are parsed
  and therefore what gets reported

Everything else is left to the commit history: dependency updates, CI, packaging
internals, refactors and tests. If a change has no entry, that is the answer to
"was this observable?", not an omission.

Write entries for someone reading the release notes, not for someone reading the
diff. Name the rule, say what changed about its behaviour, and reference the pull
request:

```markdown
- MD007: measure indentation from the end of the blockquote prefix instead of
  the start of the line (#369)
```

Mark a breaking change with a `**Breaking:**` prefix under `Changed`.

## Releasing

1. Rename `## [Unreleased]` to `## [x.y.z] - YYYY-MM-DD`, add a fresh empty
   `## [Unreleased]` above it, and update the link definitions at the bottom of
   the file.
1. Bump the version in the files the tagged commit has to be right about:
   `version` in `Cargo.toml` and `Cargo.lock`, `DEFAULT_VERSION` in
   `action/entrypoint.sh`, and the `akiomik/mado@vx.y.z` pins in `README.md`.
   The GitHub Action downloads the release `entrypoint.sh` names, so a tag that
   leaves it behind runs the previous version's binary. CI checks that these
   agree with `Cargo.toml`, so forgetting one fails before the tag.
1. Check that `Package` has passed on `main`: it builds and packages every
   platform the way CD does. The run of an earlier commit will do where only the
   version has changed since, as a macOS runner can take a while to come.
1. Tag the merged commit `vx.y.z` and push the tag, which starts CD. Do not
   publish a release by hand: releases here are immutable, so CD could not add
   the binaries to it, and its tag name could never be used again.
1. Once CD has published the release, restore anything
   [a configuration change](#changing-a-configuration-keys-shape) had to take
   out of `mado.toml`, set `version` / `prev_version` in the `justfile`, refresh
   the package manifests with `just update-homebrew`, `just update-scoop`,
   `just update-winget` and `just update-flake`, and open a pull request for
   them. Every one of these recipes downloads assets of the
   release being packaged, so none of them can run any earlier. This is also why
   `flake.nix` and the manifests under `pkg/` still name the previous version at
   the moment the tag is pushed, and why `nix run github:akiomik/mado/vx.y.z`
   gets the release before it. `just update-winget` also stamps `ReleaseDate` —
   the date WinGet shows the installer as released on — from the changelog
   heading for the version, and stops rather than leave the previous release's
   date behind if step 1 left that section undated.

CD builds the binaries for every platform and uploads them in one go once all
of them are packaged, then publishes the release. Its body is that version's
changelog section, extracted by `scripts/release/extract-changelog.sh`.

Only a `vx.y.z` tag starts CD, and a tag without the `v` is ignored with no run
to look at. It also stops before building anything if the tag disagrees with any
of the versions in step 2, or if the changelog has no section for it.

CD fails rather than add to a release, or a draft of one, that the tag already
has. If a run stopped before the release was published, delete the draft it left,
if any, and re-run the failed jobs. Once a release is published, its binaries and
its tag cannot change, so a mistake in either takes a new version.

CI checks that the section for the version in `Cargo.toml` exists, so a bump
without a changelog section fails before it reaches the tag.

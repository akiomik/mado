#!/usr/bin/env bash
#
# Check that a directory holds what a release hands out, and nothing else: an
# archive for every platform, and the checksum of each beside it.
#
# The names are the ones `action/entrypoint.sh`, the package manifests and the
# `justfile` download. Keep them in step with the matrix in
# `.github/workflows/package.yml`.
#
# Usage: check-packages.sh DIRECTORY

set -euo pipefail

if [ $# -ne 1 ]; then
  echo "usage: $0 DIRECTORY" >&2
  exit 2
fi

cd "$1"

archives=(
  mado-Linux-gnu-arm64.tar.gz
  mado-Linux-gnu-x86_64.tar.gz
  mado-Windows-msvc-x86_64.zip
  mado-macOS-arm64.tar.gz
  mado-macOS-x86_64.tar.gz
)

diff \
  <(printf '%s\n' "${archives[@]}" "${archives[@]/%/.sha256}" | sort) \
  <(printf '%s\n' * | sort)

for archive in "${archives[@]}"; do
  sha256sum --check --strict "$archive.sha256"
done

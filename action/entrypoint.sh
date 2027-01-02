#!/bin/bash

COMMAND="mado"
# The release published alongside this version of the action. The `version`
# input overrides it, because a version bump names its release before the tag
# that creates it exists.
DEFAULT_VERSION="v0.5.1"
VERSION="${INPUT_VERSION:-$DEFAULT_VERSION}"
# This ends up in a path and a URL, and a workflow can wire the input to
# anything, so accept only something shaped like one of our tags.
if [[ ! "$VERSION" =~ ^v[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?$ ]]; then
  echo "'$VERSION' is not a mado release tag" >&2
  exit 1
fi
INSTALL_DIR="$HOME/bin"
COMMAND_PATH="$INSTALL_DIR/$COMMAND"

# Known broken, tracked in #393: this tests `./mado`, not the `$COMMAND_PATH`
# below, and the script has no `set -e`. A failed download therefore falls
# through to whatever `$COMMAND_PATH` already is. Left alone here on purpose,
# so this fix stays reviewable.
if [[ ! -x "$COMMAND" ]]; then
  ARCH=$(uname -m)
  UNAME=$(uname -s)
  # Linux reports `aarch64` where the release names the same architecture
  # `arm64`; macOS reports `arm64` already. The asset names are the `archive`
  # values in `cd.yml`'s package matrix, so this mapping follows those, not what
  # `cd.yml` calls the platform.
  if [[ "$ARCH" == "aarch64" ]]; then
    ARCH="arm64"
  fi
  if [[ "$UNAME" == "Darwin" ]]; then
    DOWNLOAD_FILE="mado-macOS-$ARCH.tar.gz"
  elif [[ "$UNAME" == CYGWIN* || "$UNAME" == MINGW* || "$UNAME" == MSYS* ]]; then
    DOWNLOAD_FILE="mado-Windows-msvc-$ARCH.zip"
  else
    DOWNLOAD_FILE="mado-Linux-gnu-$ARCH.tar.gz"
  fi

  DOWNLOAD_URL="https://github.com/akiomik/mado/releases/download/$VERSION/$DOWNLOAD_FILE"

  echo "Downloading '$COMMAND' $VERSION"
  mkdir -p $INSTALL_DIR
  if [[ "$UNAME" == CYGWIN* || "$UNAME" == MINGW* || "$UNAME" == MSYS* ]] ; then
    # The shell of a Windows runner has neither `wget` nor `unzip`. The `tar`
    # that comes with Windows reads a zip, and the one on `PATH` does not.
    curl --fail --silent --show-error --location --remote-name "$DOWNLOAD_URL"
    "$(cygpath "$SYSTEMROOT")/System32/tar.exe" -xvf $DOWNLOAD_FILE -C $INSTALL_DIR "$COMMAND.exe"
  else
    wget  --progress=dot:mega "$DOWNLOAD_URL"
    tar -xvf $DOWNLOAD_FILE -C $INSTALL_DIR $COMMAND
  fi

  rm $DOWNLOAD_FILE
fi

echo "Run '$COMMAND_PATH $INPUT_ARGS'"
$COMMAND_PATH $INPUT_ARGS || true

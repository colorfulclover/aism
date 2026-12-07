#!/bin/sh
# Unpacks a release archive and checks that the binary works.
#
#   smoke.sh <archive> <version> [runner-prefix]
#
# The runner prefix (for example "arch -x86_64") runs a binary built for
# another architecture. Uses the sample sessions in this repository, so it
# needs no real data and never touches the user's home directory.
set -eu

if [ "$#" -lt 2 ]; then
  echo "usage: $0 <archive> <version> [runner-prefix]" >&2
  exit 2
fi
archive=$1
version=$2
prefix=${3:-}

root=$(cd "$(dirname "$0")/../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

tar -xzf "$archive" -C "$work"
dir=$(find "$work" -mindepth 1 -maxdepth 1 -type d)
for f in aism LICENSE README.md THIRD-PARTY-LICENSES.md; do
  [ -f "$dir/$f" ] || { echo "archive lacks $f" >&2; exit 1; }
done
[ -x "$dir/aism" ] || { echo "aism is not executable" >&2; exit 1; }

# shellcheck disable=SC2086  # the prefix is meant to split into words
run() { $prefix "$dir/aism" "$@"; }

# The binary must not carry the build user's home directory (it would show
# up in panic messages). The build remaps these paths.
if [ -n "${HOME:-}" ] && grep -aqF -- "$HOME/" "$dir/aism"; then
  echo "the binary contains the build user's home path ($HOME/)" >&2
  exit 1
fi

got=$(run --version)
[ "$got" = "aism $version" ] || { echo "version is '$got', expected 'aism $version'" >&2; exit 1; }

claude=$root/crates/aism-source-claude/tests/fixtures/projects
antigravity=$root/crates/aism-source-antigravity/tests/fixtures/antigravity-cli
export AISM_DATA_DIR="$work/data" AISM_CONFIG_DIR="$work/config"
common="--claude-dir $claude --antigravity-dir $antigravity -q"

# shellcheck disable=SC2086
list=$(run $common list --format json)
printf '%s' "$list" | grep -q '"source": "antigravity"' || { echo "list lacks antigravity sessions" >&2; exit 1; }
printf '%s' "$list" | grep -q '"source": "claude"' || { echo "list lacks claude sessions" >&2; exit 1; }
# shellcheck disable=SC2086
hits=$(run $common search fixture)
[ "$(printf '%s\n' "$hits" | wc -l)" -ge 3 ] || { echo "search found too little" >&2; exit 1; }
echo "smoke test passed: $archive"

#!/bin/sh
# Builds the release archive for one target.
#
#   package.sh <version> <target> <binary> <third-party-licenses> <out-dir>
#
# Writes <out-dir>/aism-<version>-<target>.tar.gz and prints its path. The
# archive holds one directory with the binary, LICENSE, README.md and
# THIRD-PARTY-LICENSES.md. Run it from anywhere; it finds the repository root
# from its own location. Used by the release workflow and runnable locally.
set -eu

if [ "$#" -ne 5 ]; then
  echo "usage: $0 <version> <target> <binary> <third-party-licenses> <out-dir>" >&2
  exit 2
fi
version=$1
target=$2
binary=$3
licenses=$4
out=$5

root=$(cd "$(dirname "$0")/../.." && pwd)
for f in "$binary" "$licenses" "$root/LICENSE" "$root/README.md"; do
  [ -f "$f" ] || { echo "missing file: $f" >&2; exit 1; }
done

name="aism-$version-$target"
mkdir -p "$out"
out=$(cd "$out" && pwd)
rm -rf "${out:?}/$name" "$out/$name.tar.gz"
mkdir "$out/$name"
cp "$binary" "$out/$name/aism"
chmod 755 "$out/$name/aism"
cp "$root/LICENSE" "$root/README.md" "$out/$name/"
cp "$licenses" "$out/$name/THIRD-PARTY-LICENSES.md"
(cd "$out" && tar -cf - "$name" | gzip -n -9 > "$name.tar.gz")
rm -rf "${out:?}/$name"
echo "$out/$name.tar.gz"

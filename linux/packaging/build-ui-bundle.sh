#!/usr/bin/env bash
set -euo pipefail
source_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
out_dir="${FALCO_UI_OUT:-$source_dir/dist}"
version="$(sed -n 's/^version = "\([0-9.]*\)"$/\1/p' "$source_dir/pyproject.toml")"
[[ "$(uname -s)" == Linux && "$(uname -m)" == x86_64 && -n "$version" ]]
# From its folder, so rustup uses the toolchain pinned there.
(cd "$source_dir/falco-ui" && cargo build --release --locked)
built="$source_dir/falco-ui/target/release"
for name in phonon-window phonon-overlay; do
    [[ "$("$built/$name" --version)" == "$version" ]]
done
printf '%s\n' "$version" > "$built/VERSION"
mkdir -p "$out_dir"
archive="falco-ui-v$version-linux-x86_64.tar.gz"
tar -czf "$out_dir/$archive" -C "$built" phonon-window phonon-overlay VERSION
(cd "$out_dir" && sha256sum "$archive" > SHA256SUMS.txt)
printf 'Dashboard bundle: %s/%s\n' "$out_dir" "$archive"

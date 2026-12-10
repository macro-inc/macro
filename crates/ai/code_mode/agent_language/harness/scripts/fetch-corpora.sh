#!/usr/bin/env bash
set -euo pipefail

harness_dir="$(\cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
corpora_dir="$harness_dir/.corpora"
ts_tag=v5.9.3
test262_commit=b0f0d0972a66d8d35665c16edba725889faef15b
mkdir -p "$corpora_dir"

fetch_archive() {
    local name="$1" revision="$2" url="$3"
    shift 3
    local destination="$corpora_dir/$name"
    if [[ -f "$destination/.revision" ]] && [[ "$(cat "$destination/.revision")" == "$revision" ]]; then
        return
    fi
    local temporary
    temporary="$(mktemp -d "$corpora_dir/$name.XXXXXX")"
    # Download fully before extracting so a partial response never becomes a cache hit.
    if ! curl --fail --location --retry 3 --silent --show-error "$url" -o "$temporary/archive.tar.gz"; then
        rm -rf -- "$temporary"
        return 1
    fi
    tar -xzf "$temporary/archive.tar.gz" --strip-components=1 -C "$temporary" "$@"
    rm "$temporary/archive.tar.gz"
    printf '%s\n' "$revision" > "$temporary/.revision"
    rm -rf -- "$destination"
    mv "$temporary" "$destination"
}

fetch_archive typescript "$ts_tag" \
    "https://codeload.github.com/microsoft/TypeScript/tar.gz/refs/tags/$ts_tag" \
    TypeScript-5.9.3/tests/cases/conformance TypeScript-5.9.3/tests/cases/compiler TypeScript-5.9.3/LICENSE.txt
fetch_archive test262 "$test262_commit" \
    "https://codeload.github.com/tc39/test262/tar.gz/$test262_commit" \
    "test262-$test262_commit/test" "test262-$test262_commit/LICENSE"

"${DENO:-deno}" run --config "$harness_dir/deno.json" --allow-read --allow-write "$harness_dir/scripts/prepare-corpora.ts" "$corpora_dir"

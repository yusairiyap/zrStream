#!/bin/bash
# Publishes zrStream.exe and zrStream.apk from this folder for a tag, with this version's part of
# CHANGELOG.md as notes. CI runs it. The release may be there already, made by hand on GitHub: then
# it gets the files, and the notes only if it has no text yet.
#   tools/release.sh v1.2.3
set -euo pipefail
tag=$1
files=(zrStream.exe zrStream.apk)
ls "${files[@]}" > /dev/null
notes=$(mktemp)
trap 'rm -f "$notes"' EXIT
awk -v v="## ${tag#v}" '$0 == v { on = 1; next } /^## / { on = 0 } on' CHANGELOG.md > "$notes"

if text=$(gh release view "$tag" --json body --jq .body); then
    if ! grep -q '[^[:space:]]' <<< "$text" && grep -q . "$notes"; then
        gh release edit "$tag" --notes-file "$notes"
    fi
    gh release upload "$tag" "${files[@]}" --clobber
else
    grep -q . "$notes" || { echo "CHANGELOG.md has no part for $tag" >&2; exit 1; }
    gh release create "$tag" "${files[@]}" --title "zrStream ${tag#v}" --notes-file "$notes"
fi

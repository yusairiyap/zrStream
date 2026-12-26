#!/bin/bash
# Tries tools/release.sh with a stand-in for gh. Nothing goes to GitHub.
set -euo pipefail
script=$(cd "$(dirname "$0")" && pwd)/release.sh
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir"
mkdir bin
# Without a file called text there is no release. What else it is told to do goes into said.
cat > bin/gh <<'GH'
#!/bin/bash
[ "$2" != view ] || { cat text; exit; }
echo "$*" | sed -E 's/--notes-file [^ ]+/--notes/' >> said
while [ $# -gt 0 ]; do [ "$1" != --notes-file ] || cat "$2" >> said; shift; done
GH
chmod +x bin/gh
export PATH=$dir/bin:$PATH
printf '# Changelog\n\n## 1.1.0\n- New\n## 1.0.0\n- Old\n' > CHANGELOG.md
touch zrStream.exe zrStream.apk tone-debug.apk

is() {
    [ "$(cat said 2> /dev/null)" = "$2" ] || { printf '%s:\n%s\n' "$1" "$(cat said)"; exit 1; }
    rm -f said text
}
upload='release upload v1.1.0 zrStream.exe zrStream.apk --clobber'
"$script" v1.1.0 2> /dev/null
is "none there" $'release create v1.1.0 zrStream.exe zrStream.apk --title zrStream 1.1.0 --notes\n- New'
printf ' \r\n\n' > text
"$script" v1.1.0
is "there and empty" $'release edit v1.1.0 --notes\n- New\n'"$upload"
echo "Written by hand" > text
"$script" v1.1.0
is "there with text" "$upload"
! "$script" v9.0.0 2> /dev/null || { echo "published without notes"; exit 1; }
is "nothing in the changelog" ""
rm zrStream.apk
echo > text
! "$script" v1.1.0 2> /dev/null || { echo "published without the APK"; exit 1; }
is "a file is missing" ""
echo "All good"

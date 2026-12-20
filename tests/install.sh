#!/bin/sh
# Exercise the installer with a fake download server and an isolated home.
set -eu
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
unset DOTTO_VERSION DOTTO_INSTALL_DIR
export HOME="$work/home" PATH="$work/bin:$PATH" FIXTURES="$work/dist"
mkdir -p "$work/bin" "$FIXTURES"
cat > "$work/bin/uname" <<'MOCK'
#!/bin/sh
case "$1" in
    -s) echo "$SYSTEM" ;;
    -m) echo "$ARCH" ;;
esac
MOCK
cat > "$work/bin/curl" <<'MOCK'
#!/bin/sh
set -eu
case "${DOTTO_VERSION:-latest}" in
    latest) base=latest/download ;;
    *) base=download/$DOTTO_VERSION ;;
esac
while [ "$#" -gt 0 ]; do
    case "$1" in
        https://github.com/uchihamalolan/dotto/releases/"$base"/*) file=${1##*/} ;;
        --connect-timeout) shift; connect=$1 ;;
        --max-time) shift; limit=$1 ;;
        -o) shift; output=$1 ;;

    esac
    shift
done
test "$connect" -eq 15
test "$limit" -eq 90
if [ "$file" = "${TIMEOUT_FILE:-}" ]; then exit 28; fi
cp "$FIXTURES/$file" "$output"
MOCK
chmod +x "$work/bin/"*
for platform in macos-arm64 macos-x86_64 linux-arm64 linux-x86_64; do
    printf '%s\n' "$platform" > "$FIXTURES/dotto-$platform"
done
(
    cd "$FIXTURES"
    if command -v sha256sum >/dev/null; then
        sha256sum dotto-* > SHA256SUMS
    else
        shasum -a 256 dotto-* > SHA256SUMS
    fi
)
check_install() {
    SYSTEM=$1 ARCH=$2 sh install.sh 2>"$work/progress"
    grep -q "Detected $3" "$work/progress"
    grep -q "Downloading dotto-$3" "$work/progress"
    grep -q "SHA-256 verified" "$work/progress"
    path=${DOTTO_INSTALL_DIR:-"$HOME/.local/bin"}/dotto
    test -x "$path"
    cmp "$path" "$FIXTURES/dotto-$3"
}
check_install Darwin arm64 macos-arm64
grep -q "latest stable" "$work/progress"
test ! -e "$HOME/.zprofile"
printf '%s\n' 'export PATH="$HOME/.local/bin:$PATH"' > "$work/profile"
cp "$work/profile" "$HOME/.zprofile"
printf 'old binary\n' > "$HOME/.local/bin/dotto"
check_install Darwin arm64 macos-arm64
cmp "$work/profile" "$HOME/.zprofile"
export DOTTO_VERSION=dev
check_install Darwin x86_64 macos-x86_64
export DOTTO_INSTALL_DIR="$HOME/custom bin" DOTTO_VERSION=v0.1.0
check_install Linux aarch64 linux-arm64
check_install Linux x86_64 linux-x86_64
for file in dotto-linux-x86_64 SHA256SUMS; do
    if TIMEOUT_FILE=$file SYSTEM=Linux ARCH=x86_64 sh install.sh 2>"$work/error"; then
        echo "Unexpected success on timeout" >&2
        exit 1
    fi
    grep -q "timed out for $file" "$work/error"
    test "$(cat "$DOTTO_INSTALL_DIR/dotto")" = linux-x86_64
done
echo corrupt > "$FIXTURES/dotto-linux-x86_64"
if SYSTEM=Linux ARCH=x86_64 sh install.sh 2>"$work/error"; then
    echo "Unexpected success with a bad checksum" >&2
    exit 1
fi
grep -q 'SHA-256 mismatch' "$work/error"
test "$(cat "$DOTTO_INSTALL_DIR/dotto")" = linux-x86_64
echo "Installer checks passed"

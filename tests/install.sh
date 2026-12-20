#!/bin/sh
# Exercise the installer with a fake download server and an isolated home.
set -eu
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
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
while [ "$#" -gt 0 ]; do
    case "$1" in
        https://github.com/uchihamalolan/dotto/releases/download/"${DOTTO_VERSION:-dev}"/*) file=${1##*/} ;;
        -o) shift; cp "$FIXTURES/$file" "$1" || exit 1 ;;
    esac
    shift
done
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
    SYSTEM=$1 ARCH=$2 sh install.sh
    path=${DOTTO_INSTALL_DIR:-"$HOME/.local/bin"}/dotto
    test -x "$path"
    cmp "$path" "$FIXTURES/dotto-$3"
}
check_install Darwin arm64 macos-arm64
check_install Darwin x86_64 macos-x86_64
export DOTTO_INSTALL_DIR="$HOME/custom bin" DOTTO_VERSION=v0.1.0
check_install Linux aarch64 linux-arm64
check_install Linux x86_64 linux-x86_64
echo corrupt > "$FIXTURES/dotto-linux-x86_64"
if SYSTEM=Linux ARCH=x86_64 sh install.sh 2>"$work/error"; then
    echo "Unexpected success with a bad checksum" >&2
    exit 1
fi
grep -q 'SHA-256 mismatch' "$work/error"
test "$(cat "$DOTTO_INSTALL_DIR/dotto")" = linux-x86_64
echo "Installer checks passed"

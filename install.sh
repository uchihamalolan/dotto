#!/bin/sh
# Download one prebuilt Dotto binary without running it or changing shell profiles.
set -eu

fail() {
    printf 'dotto: %s\n' "$*" >&2
    exit 1
}

download() {
    printf '  ↓ Downloading %s…\n' "$1" >&2
    if curl -fSL --progress-bar --proto '=https' --proto-redir '=https' \
        --connect-timeout 15 --max-time 90 "$url/$1" -o "$tmp/$1"; then
        return
    else
        status=$?
    fi
    case "$status" in
        28) fail "download timed out for $1. Check your connection and retry." ;;
        22) fail "could not fetch $1. Check that the $version release is available." ;;
        *) fail "download failed for $1 (curl exit $status). Check the error above." ;;
    esac
}

install_dotto() {
    printf '\n  ドット  Dotto\n\n' >&2
    version=${DOTTO_VERSION:-latest}
    releases=https://github.com/uchihamalolan/dotto/releases
    case "$version" in
        latest) url=$releases/latest/download; version="latest stable" ;;
        dev) url=$releases/download/dev ;;
        v*) printf '%s\n' "$version" | grep -Eq '^v[0-9]+\.[0-9]+\.[0-9]+$' || fail "expected latest, dev or vX.Y.Z"
            url=$releases/download/$version ;;
        *) fail "expected latest, dev or vX.Y.Z" ;;
    esac
    case "$(uname -s)-$(uname -m)" in
        Darwin-arm64) platform=macos-arm64 ;;
        Darwin-x86_64) platform=macos-x86_64 ;;
        Linux-aarch64|Linux-arm64) platform=linux-arm64 ;;
        Linux-x86_64) platform=linux-x86_64 ;;
        *) fail "unsupported platform" ;;
    esac
    printf '  ✓ Detected %s (%s)\n' "$platform" "$version" >&2

    dest=${DOTTO_INSTALL_DIR:-"$HOME/.local/bin"}
    case "$dest" in /*) ;; *) fail "use an absolute install directory" ;; esac
    command -v curl >/dev/null || fail "curl is required"
    command -v git >/dev/null || fail "Git is required by Dotto"
    mkdir -p "$dest"
    [ ! -d "$dest/dotto" ] && [ ! -L "$dest/dotto" ] || fail "refusing to replace a directory or symbolic link"
    tmp=$(mktemp -d "$dest/.dotto.XXXXXXXX")
    trap 'rm -rf "$tmp"' EXIT
    trap 'exit 1' HUP INT TERM

    asset=dotto-$platform
    download "$asset"
    wc -c < "$tmp/$asset" | awk '{printf "  ✓ Downloaded %.2f MB\n", $1 / 1000000}' >&2
    download SHA256SUMS
    expected=$(awk -v name="$asset" '$2 == name { print $1 }' "$tmp/SHA256SUMS")
    [ "${#expected}" -eq 64 ] || fail "invalid or missing SHA-256 for $asset"
    if command -v sha256sum >/dev/null; then
        digest=$(sha256sum < "$tmp/$asset")
    elif command -v shasum >/dev/null; then
        digest=$(shasum -a 256 < "$tmp/$asset")
    else
        fail "install sha256sum or shasum to verify the download"
    fi
    [ "${digest%% *}" = "$expected" ] || fail "SHA-256 mismatch for $asset"
    printf '  ✓ SHA-256 verified\n' >&2
    chmod 755 "$tmp/$asset"
    mv -f "$tmp/$asset" "$dest/dotto"
    printf '  ✓ Installed to %s/dotto\n' "$dest"
    case ":${PATH:-}:" in
        *":$dest:"*) ;;
        *) printf 'Add %s to your PATH to run dotto.\n' "$dest" ;;
    esac
}

install_dotto

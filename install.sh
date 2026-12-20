#!/bin/sh
# Download one prebuilt Dotto binary without running it or changing shell profiles.
set -eu

fail() {
    printf 'dotto: %s\n' "$*" >&2
    exit 1
}

install_dotto() {
    version=${DOTTO_VERSION:-dev}
    case "$version" in
        dev) ;;
        v*) printf '%s\n' "$version" | grep -Eq '^v[0-9]+\.[0-9]+\.[0-9]+$' || fail "expected dev or vX.Y.Z" ;;
        *) fail "expected dev or vX.Y.Z" ;;
    esac
    case "$(uname -s)-$(uname -m)" in
        Darwin-arm64) platform=macos-arm64 ;;
        Darwin-x86_64) platform=macos-x86_64 ;;
        Linux-aarch64|Linux-arm64) platform=linux-arm64 ;;
        Linux-x86_64) platform=linux-x86_64 ;;
        *) fail "unsupported platform" ;;
    esac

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
    url=https://github.com/uchihamalolan/dotto/releases/download/$version
    for file in "$asset" SHA256SUMS; do
        curl -fsSL --proto '=https' --proto-redir '=https' --retry 3 "$url/$file" -o "$tmp/$file"
    done
    expected=$(awk -v name="$asset" '$2 == name { print $1 }' "$tmp/SHA256SUMS")
    [ "${#expected}" -eq 64 ] || fail "invalid or missing SHA-256 for $asset"
    if command -v sha256sum >/dev/null; then
        digest=$(sha256sum < "$tmp/$asset")
    else
        digest=$(shasum -a 256 < "$tmp/$asset")
    fi
    [ "${digest%% *}" = "$expected" ] || fail "SHA-256 mismatch for $asset"
    chmod 755 "$tmp/$asset"
    mv -f "$tmp/$asset" "$dest/dotto"
    printf 'Installed %s (%s) at %s/dotto\n' "$asset" "$version" "$dest"
    case ":${PATH:-}:" in
        *":$dest:"*) ;;
        *) printf 'Add %s to your PATH to run dotto.\n' "$dest" ;;
    esac
}

install_dotto

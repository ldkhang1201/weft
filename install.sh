#!/bin/sh
set -eu

repo="ldkhang1201/weft"
dir="${WEFT_INSTALL_DIR:-$HOME/.local/bin}"
version="${WEFT_VERSION:-latest}"

case "$(uname -s)" in
  Darwin) os="apple-darwin" ;;
  Linux) os="unknown-linux-musl" ;;
  *) echo "weft: unsupported OS $(uname -s)" >&2; exit 1 ;;
esac

case "$(uname -m)" in
  arm64|aarch64) arch="aarch64" ;;
  x86_64|amd64) arch="x86_64" ;;
  *) echo "weft: unsupported architecture $(uname -m)" >&2; exit 1 ;;
esac

asset="weft-$arch-$os.tar.gz"
if [ "$version" = latest ]; then
  base="https://github.com/$repo/releases/latest/download"
else
  base="https://github.com/$repo/releases/download/$version"
fi

mkdir -p "$dir"
tmp="$(mktemp -d "$dir/.weft.XXXXXXXX")"
trap 'rm -rf "$tmp"' EXIT

download() {
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL "$base/$1" -o "$tmp/$1"
  elif command -v wget >/dev/null 2>&1; then
    wget -qO "$tmp/$1" "$base/$1"
  else
    echo "weft: need curl or wget" >&2; exit 1
  fi
}

echo "Downloading $base/$asset"
download SHA256SUMS
download "$asset"
expected=$(awk -v name="$asset" 'NF == 2 && $2 == name {print $1}' "$tmp/SHA256SUMS")
if command -v sha256sum >/dev/null 2>&1; then
  actual=$(sha256sum < "$tmp/$asset")
elif command -v shasum >/dev/null 2>&1; then
  actual=$(shasum -a 256 < "$tmp/$asset")
else
  echo "weft: need sha256sum or shasum" >&2; exit 1
fi
if [ -z "$expected" ] || [ "$expected" != "${actual%% *}" ]; then
  echo "weft: missing or incorrect SHA256 checksum for $asset" >&2
  exit 1
fi

tar xzf "$tmp/$asset" -C "$tmp" weft
chmod 755 "$tmp/weft"
mv -f "$tmp/weft" "$dir/weft"
echo "Installed weft to $dir/weft"

case ":$PATH:" in
  *":$dir:"*) ;;
  *) echo "Add $dir to your PATH, e.g.: echo 'export PATH=\"$dir:\$PATH\"' >> ~/.profile" ;;
esac

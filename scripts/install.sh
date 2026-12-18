#!/usr/bin/env sh
# PeltyCMS installer for Linux and macOS.
#
#   curl -fsSL https://raw.githubusercontent.com/MythicalLTD/PeltyCMS/develop/scripts/install.sh | sh
#   curl -fsSL …/install.sh | sh -s -- --nightly --package
#
# Options:
#   --nightly          install the nightly build instead of the latest stable release
#   --version vX.Y.Z   install a specific release
#   --dir PATH         install folder (default: /opt/peltycms as root, else ~/.local/share/peltycms)
#   --package          (Linux, root) install the system package: apt repo on Debian/Ubuntu,
#                      .rpm via dnf/zypper elsewhere. Packages: peltycms / peltycms-dev
set -eu

REPO=${PELTYCMS_REPO:-MythicalLTD/PeltyCMS}
TAG=""
CHANNEL=stable
PACKAGE=0
if [ "$(id -u)" = 0 ]; then DIR=/opt/peltycms; else DIR="$HOME/.local/share/peltycms"; fi

while [ $# -gt 0 ]; do
  case "$1" in
    --nightly) CHANNEL=nightly; TAG=nightly ;;
    --version) TAG="$2"; shift ;;
    --dir) DIR="$2"; shift ;;
    --package) PACKAGE=1 ;;
    -h|--help) echo "usage: install.sh [--nightly|--version vX.Y.Z] [--dir PATH] [--package]"; exit 0 ;;
    *) echo "unknown option: $1" >&2; exit 1 ;;
  esac
  shift
done

say() { printf '\033[1;32m==>\033[0m %s\n' "$*"; }
die() { printf '\033[1;31merror:\033[0m %s\n' "$*" >&2; exit 1; }
need() { command -v "$1" >/dev/null 2>&1 || die "$1 is required"; }
need curl
need tar

# Stable PeltyCMS tags are vX.Y.Z. The repo also holds releases of the previous
# product (3.5.4-aurora, 3.2.3), which GitHub may report as the latest.
latest_stable() {
  tag=$(curl -fsSL "https://api.github.com/repos/$REPO/releases/latest" | grep -o '"tag_name": *"[^"]*"' | sed 's/.*"\([^"]*\)"$/\1/')
  printf '%s' "$tag" | grep -Eq '^v[0-9]+\.[0-9]+\.[0-9]+$' || die "no stable release has been published yet; use --nightly"
  printf '%s' "$tag"
}

case "$(uname -s)" in
  Linux) os=unknown-linux-gnu ;;
  Darwin) os=apple-darwin ;;
  *) die "unsupported OS $(uname -s)" ;;
esac
case "$(uname -m)" in
  x86_64|amd64) arch=x86_64 ;;
  aarch64|arm64) arch=aarch64 ;;
  armv7l|armv7|armhf) arch=armv7; os=unknown-linux-gnueabihf ;;
  i386|i686) arch=i686 ;;
  *) die "unsupported CPU $(uname -m)" ;;
esac
# Apple Silicon running a Rosetta shell: prefer the native build.
if [ "$os" = apple-darwin ] && [ "$(sysctl -n hw.optional.arm64 2>/dev/null || echo 0)" = 1 ]; then arch=aarch64; fi
target="$arch-$os"

# ---- system package mode --------------------------------------------------
if [ "$PACKAGE" = 1 ]; then
  [ "$(uname -s)" = Linux ] || die "--package is for Linux"
  [ "$(id -u)" = 0 ] || die "--package needs root (sudo)"
  pkg=peltycms
  [ "$CHANNEL" = nightly ] && pkg=peltycms-dev
  if command -v apt-get >/dev/null 2>&1; then
    say "Adding the MythicalSystems apt repository"
    apt-get update -qq
    apt-get install -y -qq ca-certificates curl gnupg >/dev/null
    install -d -m 0755 /etc/apt/keyrings
    curl -fsSL https://apt.mythicalsystems.org/repository/keys/public.gpg | gpg --dearmor --yes -o /etc/apt/keyrings/mythicalsystems.gpg
    chmod a+r /etc/apt/keyrings/mythicalsystems.gpg
    echo "deb [arch=$(dpkg --print-architecture) signed-by=/etc/apt/keyrings/mythicalsystems.gpg] https://apt.mythicalsystems.org/repository/MythicalSystems/ stable main" \
      > /etc/apt/sources.list.d/mythicalsystems.list
    apt-get update -qq
    if [ -n "$TAG" ] && [ "$TAG" != "nightly" ]; then
      # Match scripts/build-packages.sh + packaging/nfpm.yaml release: "1"
      # (hyphens → tildes, then Debian revision -1).
      ver="${TAG#v}"
      ver=$(printf '%s' "$ver" | tr '-' '~')
      pkg_ver="${ver}-1"
      say "Installing $pkg=$pkg_ver"
      apt-get install -y "$pkg=$pkg_ver" \
        || die "apt has no $pkg version matching --version $TAG (tried $pkg=$pkg_ver)"
    else
      say "Installing $pkg"
      apt-get install -y "$pkg"
    fi
  else
    case "$arch" in x86_64) rarch=x86_64 ;; aarch64) rarch=aarch64 ;; armv7) rarch=armv7hl ;; i686) rarch=i386 ;; esac
    [ -n "$TAG" ] || TAG=$(latest_stable)
    url=$(curl -fsSL "https://api.github.com/repos/$REPO/releases/tags/$TAG" | grep -o '"browser_download_url": *"[^"]*"' \
      | sed 's/.*"\(http[^"]*\)"/\1/' | grep "/$pkg-[0-9][^/]*\.$rarch\.rpm\$" | head -n1)
    [ -n "$url" ] || die "no $pkg .rpm for $rarch in release $TAG"
    tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
    say "Downloading $(basename "$url")"
    curl -fL --progress-bar -o "$tmp/$pkg.rpm" "$url"
    if command -v dnf >/dev/null 2>&1; then dnf install -y "$tmp/$pkg.rpm"
    elif command -v zypper >/dev/null 2>&1; then zypper --non-interactive install --allow-unsigned-rpm "$tmp/$pkg.rpm"
    elif command -v yum >/dev/null 2>&1; then yum install -y "$tmp/$pkg.rpm"
    else die "no apt, dnf, zypper or yum found; use the plain install (without --package)"; fi
  fi
  say "Done. Config: /etc/peltycms/peltycms.env · CLI: pelty help · logs: journalctl -u peltycms -f"
  exit 0
fi

[ -n "$TAG" ] || TAG=$(latest_stable)
api="https://api.github.com/repos/$REPO/releases/tags/$TAG"
say "Looking up the $TAG release of $REPO for $target"
json=$(curl -fsSL -H 'Accept: application/vnd.github+json' "$api") || die "release not found"
urls=$(printf '%s' "$json" | grep -o '"browser_download_url": *"[^"]*"' | sed 's/.*"\(http[^"]*\)"/\1/')
asset=$(printf '%s\n' "$urls" | grep -- "pelty-server-.*-$target.tar.gz\$" | head -n1)
sums=$(printf '%s\n' "$urls" | grep -E 'SHA256SUMS(\.txt)?$' | head -n1)
[ -n "$asset" ] || die "this release has no build for $target"

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
name=$(basename "$asset")
say "Downloading $name"
curl -fL --progress-bar -o "$tmp/$name" "$asset"
if [ -n "$sums" ]; then
  curl -fsSL -o "$tmp/SHA256SUMS.txt" "$sums"
  expected=$(grep " \*\{0,1\}$name\$" "$tmp/SHA256SUMS.txt" | cut -d' ' -f1)
  if command -v sha256sum >/dev/null; then actual=$(sha256sum "$tmp/$name" | cut -d' ' -f1); else actual=$(shasum -a 256 "$tmp/$name" | cut -d' ' -f1); fi
  [ "$expected" = "$actual" ] || die "checksum mismatch for $name"
  say "Checksum OK"
fi

tar xzf "$tmp/$name" -C "$tmp"
src=$(dirname "$(find "$tmp" -name pelty-server -type f | head -n1)")
mkdir -p "$DIR"
cp "$src/pelty-server" "$DIR/pelty-server.new" && chmod 755 "$DIR/pelty-server.new" && mv -f "$DIR/pelty-server.new" "$DIR/pelty-server"
ln -sfn pelty-server "$DIR/pelty"
[ -f "$DIR/.env" ] || { [ -f "$src/.env.example" ] && cp "$src/.env.example" "$DIR/.env" || true; }
"$DIR/pelty-server" --version
say "Installed to $DIR — edit $DIR/.env then run: cd $DIR && ./pelty-server"

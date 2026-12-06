#!/usr/bin/env bash
# Build .deb and .rpm packages from the release archives.
#
#   PACKAGE_CHANNEL=prod|dev  RELEASE_VERSION=1.2.3  ./scripts/build-packages.sh <archives-dir>
#
# <archives-dir> holds pelty-server-<version>-<target>.tar.gz for Linux gnu targets
# (what the Release workflow builds). Packages land in dist/packages/.
#   prod -> peltycms      version RELEASE_VERSION (e.g. 1.2.3)
#   dev  -> peltycms-dev  version <Cargo version>~dev+<UTC timestamp>.<short sha>
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

ARCHIVES="${1:?usage: build-packages.sh <archives-dir>}"
CHANNEL="${PACKAGE_CHANNEL:-prod}"
OUT="${OUT_DIR:-dist/packages}"
FORMATS="${FORMATS:-deb rpm}"
ARCHIVE_VERSION="${ARCHIVE_VERSION:-}"

# rust target -> nfpm arch (nfpm maps these to amd64/arm64/armhf/i386 for deb
# and x86_64/aarch64/armv7hl/i386 for rpm)
declare -A ARCH=(
  [x86_64-unknown-linux-gnu]=amd64
  [aarch64-unknown-linux-gnu]=arm64
  [armv7-unknown-linux-gnueabihf]=arm7
  [i686-unknown-linux-gnu]=386
)

cargo_version="$(awk '/^\[workspace.package\]/{p=1} p&&/^version/{gsub(/"/,""); print $3; exit}' Cargo.toml)"
cargo_version="${cargo_version:-0.1.0}"
case "$CHANNEL" in
  dev)
    name=peltycms-dev
    conflict=peltycms
    sha="$(git rev-parse --short=7 HEAD 2>/dev/null || echo local)"
    version="${PKG_VERSION:-${cargo_version}~dev+$(date -u +%Y%m%d%H%M%S).${sha}}"
    ;;
  prod)
    name=peltycms
    conflict=peltycms-dev
    version="${PKG_VERSION:-${RELEASE_VERSION:-$cargo_version}}"
    version="${version#v}"
    ;;
  *) echo "PACKAGE_CHANNEL must be prod or dev" >&2; exit 1 ;;
esac
# Debian/RPM versions cannot contain '-' (it separates the package release).
version="${version//-/\~}"

if ! command -v nfpm >/dev/null 2>&1; then
  echo "nfpm not found; installing from the GoReleaser apt repo..."
  echo 'deb [trusted=yes] https://repo.goreleaser.com/apt/ /' | sudo tee /etc/apt/sources.list.d/goreleaser.list >/dev/null
  sudo apt-get update -qq
  sudo apt-get install -y -qq nfpm
fi

mkdir -p "$OUT"
: > "$OUT/.manifest"
echo "Building $name $version ($FORMATS)"

for target in "${!ARCH[@]}"; do
  # Do not quote the version glob — `"${ARCHIVE_VERSION:-*}"` would stay literal `*`.
  ver_glob="${ARCHIVE_VERSION:-*}"
  # shellcheck disable=SC2086
  archive=$(ls "$ARCHIVES"/pelty-server-${ver_glob}-"$target".tar.gz 2>/dev/null | head -n1 || true)
  if [[ -z "$archive" ]]; then
    echo "  skip $target (no archive)"
    continue
  fi
  arch=${ARCH[$target]}
  echo "==> $target ($arch)"

  rm -rf build/pkg build/extract
  mkdir -p build/pkg build/extract
  tar xzf "$archive" -C build/extract
  src=$(dirname "$(find build/extract -name pelty-server -type f -perm -u+x | head -n1)")
  cp "$src/pelty-server" build/pkg/pelty-server

  # Packaged config: system paths + documented options from .env.example.
  {
    echo "# PeltyCMS configuration. After editing: sudo systemctl restart peltycms"
    echo "# Docs: /usr/share/doc/peltycms and https://github.com/MythicalLTD/PeltyCMS"
    echo
    echo "PELTY_BIND=0.0.0.0:8080"
    echo "PELTY_PUBLIC_URL=http://localhost:8080"
    echo "PELTY_COOKIE_SECURE=false"
    echo "PELTY_EULA=true"
    echo "PELTY_BACKUP_DIR=/var/lib/peltycms/backups"
    echo "RUST_LOG=info,sqlx=warn"
    echo
    echo "# Required: PostgreSQL connection string"
    echo "# DATABASE_URL=postgres://peltycms:change-me@127.0.0.1:5432/peltycms"
    echo
    echo "# Optional Redis for multi-instance"
    echo "# PELTY_REDIS_URL=redis://127.0.0.1:6379/0"
    echo
    echo "# Secrets at rest (TOTP). Generate: openssl rand -base64 32"
    echo "# PELTY_ENCRYPTION_KEY="
    echo
    if [[ -f .env.example ]]; then
      # Keep commented hints from the example, skip bind/url we already set.
      sed -e '/^DATABASE_URL=/d' \
          -e '/^PELTY_BIND=/d' \
          -e '/^PELTY_PUBLIC_URL=/d' \
          -e '/^PELTY_COOKIE_SECURE=/d' \
          -e '/^RUST_LOG=/d' \
          -e '/^# PELTY_BACKUP_DIR=/d' \
          .env.example
    fi
  } > build/pkg/peltycms.env

  for fmt in $FORMATS; do
    NFPM_NAME="$name" NFPM_CONFLICT="$conflict" NFPM_ARCH="$arch" NFPM_VERSION="$version" \
      nfpm pkg --packager "$fmt" --config packaging/nfpm.yaml --target "$OUT/" | tail -n1
  done
done

rm -rf build/pkg build/extract
find "$OUT" -maxdepth 1 \( -name '*.deb' -o -name '*.rpm' \) | sort > "$OUT/.manifest"
echo "$version" > "$OUT/.version"
echo "$name" > "$OUT/.package"
echo
echo "Built $(wc -l < "$OUT/.manifest") package(s):"
ls -lh "$OUT"/*.deb "$OUT"/*.rpm 2>/dev/null || true

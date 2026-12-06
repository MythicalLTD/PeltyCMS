#!/usr/bin/env bash
# Install a .deb/.rpm inside a clean distro container and check the binary works.
#   package-test.sh <package-file>
set -euo pipefail
pkg=$1

if [[ "$pkg" == *.deb ]]; then
  export DEBIAN_FRONTEND=noninteractive
  apt-get update -qq
  apt-get install -y -qq "./$pkg"
  dpkg -s "$(dpkg-deb -f "$pkg" Package)" | grep -E '^(Package|Version|Architecture):'
else
  if command -v dnf >/dev/null; then dnf install -y -q "./$pkg"; else zypper --non-interactive --no-gpg-checks install --allow-unsigned-rpm "./$pkg"; fi
  rpm -qi "$(rpm -qp --qf '%{NAME}' "$pkg")" | grep -E '^(Name|Version|Architecture)'
fi

pelty-server --version
pelty --version
getent passwd peltycms
test -f /usr/lib/systemd/system/peltycms.service
test "$(stat -c %a /etc/peltycms/peltycms.env)" = 640
test -d /var/lib/peltycms
test -e /var/lib/peltycms/.env
# Read all help output (avoid grep -q early-close / pipefail false fail).
pelty help | grep Users >/dev/null

echo "package test passed: $pkg"

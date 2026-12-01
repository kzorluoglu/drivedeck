#!/bin/bash
# Turns a fresh Raspberry Pi OS Lite (64 bit, Bookworm or newer) into a DriveDeck system: builds the
# compositor and the host, installs them to /opt/drivedeck and starts DriveDeck on boot on tty1.
#
#   git clone <repo> && cd drivedeck && sudo os/pi/install.sh
#
# Run it as root through sudo from the user that should own the session (the default Pi user).
# Undo: sudo systemctl disable --now drivedeck && sudo systemctl enable getty@tty1
set -euo pipefail

if [[ $EUID -ne 0 || -z "${SUDO_USER:-}" ]]; then
  echo "Run with sudo from a normal user: sudo os/pi/install.sh" >&2
  exit 1
fi

REPO="$(cd "$(dirname "$0")/../.." && pwd)"
TARGET=/opt/drivedeck

echo "==> System packages"
apt-get update
apt-get install -y --no-install-recommends \
  build-essential pkg-config curl \
  libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev \
  libudev-dev libinput-dev libseat-dev libgbm-dev libxkbcommon-dev libegl-dev libgles-dev libdrm-dev \
  libwayland-dev libfontconfig-dev libpixman-1-dev bubblewrap chromium alsa-utils \
  pipewire wireplumber espeak-ng fonts-noto-core

echo "==> Rust toolchain for $SUDO_USER"
if ! sudo -u "$SUDO_USER" bash -lc 'command -v cargo' >/dev/null; then
  sudo -u "$SUDO_USER" bash -c 'curl --proto "=https" --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y'
fi

echo "==> Build"
sudo -u "$SUDO_USER" bash -lc "cd '$REPO' && cargo build --release"

echo "==> Install to $TARGET"
mkdir -p "$TARGET"
install -m 755 "$REPO/target/release/drivedeck" "$TARGET/drivedeck"
install -m 755 "$REPO/target/release/drivedeck-compositor" "$TARGET/drivedeck-compositor"
rm -rf "$TARGET/ui" "$TARGET/kit"
cp -r "$REPO/ui" "$TARGET/ui"
mkdir -p "$TARGET/kit"
cp -r "$REPO/kit/layout.json" "$REPO/kit/web" "$TARGET/kit/"

echo "==> Chromium privacy policy"
mkdir -p /etc/chromium/policies/managed
install -m 644 "$REPO/os/pi/chromium-policies.json" /etc/chromium/policies/managed/drivedeck.json

echo "==> Autostart on tty1"
sed "s/@USER@/$SUDO_USER/" "$REPO/os/pi/drivedeck.service" > /etc/systemd/system/drivedeck.service
systemctl daemon-reload
systemctl disable getty@tty1 || true
systemctl enable drivedeck
systemctl set-default graphical.target

echo "Done. Reboot to start DriveDeck: sudo reboot"

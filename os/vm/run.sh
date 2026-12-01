#!/bin/bash
# Debian 13 (arm64) in QEMU as a stand-in for the Raspberry Pi: tests os/pi/install.sh and shows
# DriveDeck booting straight into the kiosk on a 1920x720 screen. Made for Apple Silicon Macs
# (QEMU from Homebrew, hvf acceleration).
#
#   os/vm/run.sh create   download the Debian cloud image, make the disk and the cloud-init seed
#   os/vm/run.sh start    boot the VM in a window (SSH on localhost:2222)
#   os/vm/run.sh deploy   copy the repo into the VM and run os/pi/install.sh there
#   os/vm/run.sh ssh      shell in the VM as user "drive"
#   os/vm/run.sh stop     shut the VM down
#
# The VM lives in $DRIVEDECK_VM_DIR (default ~/.cache/drivedeck-vm), not in the repo.
set -euo pipefail

REPO="$(cd "$(dirname "$0")/../.." && pwd)"
DIR="${DRIVEDECK_VM_DIR:-$HOME/.cache/drivedeck-vm}"
IMAGE_URL=https://cloud.debian.org/images/cloud/trixie/latest/debian-13-generic-arm64.qcow2
SSH_PORT=2222
KEY="$DIR/id_ed25519"
SSH=(ssh -i "$KEY" -p "$SSH_PORT" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR drive@localhost)

create() {
  mkdir -p "$DIR"
  [[ -f "$DIR/base.qcow2" ]] || curl -L --fail -o "$DIR/base.qcow2" "$IMAGE_URL"
  [[ -f "$KEY" ]] || ssh-keygen -q -t ed25519 -N "" -C drivedeck-vm -f "$KEY"

  rm -f "$DIR/disk.qcow2"
  qemu-img create -q -f qcow2 -F qcow2 -b "$DIR/base.qcow2" "$DIR/disk.qcow2" 20G
  cp /opt/homebrew/share/qemu/edk2-arm-vars.fd "$DIR/vars.fd"

  local seed="$DIR/seed"
  rm -rf "$seed" "$DIR/seed.iso"
  mkdir -p "$seed"
  cat > "$seed/meta-data" <<EOF
instance-id: drivedeck-vm
local-hostname: drivedeck
EOF
  cat > "$seed/user-data" <<EOF
#cloud-config
users:
  - name: drive
    shell: /bin/bash
    sudo: ALL=(ALL) NOPASSWD:ALL
    groups: [video, render, audio, input]
    ssh_authorized_keys:
      - $(cat "$KEY.pub")
packages: [rsync]
# The virtual GPU offers many modes, pin the one of the 12.3 inch car screen.
write_files:
  - path: /etc/default/grub.d/90-drivedeck.cfg
    content: |
      GRUB_CMDLINE_LINUX_DEFAULT="\$GRUB_CMDLINE_LINUX_DEFAULT video=Virtual-1:1920x720"
runcmd:
  - [update-grub]
EOF
  hdiutil makehybrid -quiet -iso -joliet -default-volume-name cidata -o "$DIR/seed.iso" "$seed"
  echo "VM created in $DIR"
}

start() {
  [[ -f "$DIR/disk.qcow2" ]] || { echo "Run '$0 create' first" >&2; exit 1; }
  nohup qemu-system-aarch64 \
    -machine virt -accel hvf -cpu host -smp 8 -m 6144 \
    -drive if=pflash,format=raw,readonly=on,file=/opt/homebrew/share/qemu/edk2-aarch64-code.fd \
    -drive if=pflash,format=raw,file="$DIR/vars.fd" \
    -drive if=virtio,format=qcow2,file="$DIR/disk.qcow2" \
    -drive if=virtio,format=raw,readonly=on,file="$DIR/seed.iso" \
    -device virtio-gpu-pci,xres=1920,yres=720 \
    -device qemu-xhci -device usb-kbd -device usb-tablet \
    -nic user,model=virtio-net-pci,hostfwd=tcp:127.0.0.1:${SSH_PORT}-:22,hostfwd=tcp::8640-:8640 \
    -display cocoa \
    -serial file:"$DIR/serial.log" \
    -monitor unix:"$DIR/monitor.sock",server,nowait \
    -name DriveDeck-VM >"$DIR/qemu.log" 2>&1 &
  disown
  echo "Booting, waiting for SSH ..."
  for _ in $(seq 120); do
    "${SSH[@]}" -o ConnectTimeout=2 true 2>/dev/null && { echo "VM is up"; return; }
    sleep 2
  done
  echo "No SSH after 4 minutes" >&2
  exit 1
}

deploy() {
  rsync -a --delete --exclude target --exclude .git -e "ssh -i $KEY -p $SSH_PORT -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR" \
    "$REPO/" drive@localhost:drivedeck/
  "${SSH[@]}" 'cd drivedeck && sudo os/pi/install.sh'
  echo "Installed. Reboot the VM to see the kiosk: $0 ssh sudo reboot"
}

stop() {
  echo system_powerdown | nc -U "$DIR/monitor.sock" >/dev/null 2>&1 || true
}

case "${1:-}" in
  create) create ;;
  start) start ;;
  deploy) deploy ;;
  ssh) shift; "${SSH[@]}" "$@" ;;
  stop) stop ;;
  *) sed -n '2,12p' "$0"; exit 1 ;;
esac

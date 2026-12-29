#!/usr/bin/env bash
# Native Linux VM on macOS (QEMU + HVF) for running the Linux build
# windowed and measuring it. CPU virtualization is near-native; the GPU
# is NOT: Homebrew QEMU has no virtio-gpu-gl, so all rendering in the
# guest goes through Mesa's software rasterizer (lavapipe/llvmpipe).
# Treat in-guest CPU numbers as software-rendering numbers.
#
#   dev/linux-vm.sh setup   # download Fedora Cloud image + seed (once)
#   dev/linux-vm.sh boot    # boot headless with SSH on localhost:2222
#   dev/linux-vm.sh push    # copy the dist/linux package into the guest
#   dev/linux-vm.sh bench   # windowed run under cage; fps/cpu/rss
#   dev/linux-vm.sh ssh     # interactive shell
set -euo pipefail
cd "$(dirname "$0")/.."
VM=references/vm
IMG_URL="https://download.fedoraproject.org/pub/fedora/linux/releases/42/Cloud/aarch64/images/Fedora-Cloud-Base-Generic-42-1.1.aarch64.qcow2"
SSH_OPTS=(-p 2222 -i "$VM/vmkey" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null)

case "${1:-}" in
setup)
  mkdir -p "$VM"
  [ -f "$VM/fedora42.qcow2" ] || curl -L -o "$VM/fedora42.qcow2" "$IMG_URL"
  [ -f "$VM/vmkey" ] || ssh-keygen -t ed25519 -N "" -f "$VM/vmkey" -C rngpu-vm -q
  mkdir -p "$VM/seed"
  {
    echo "#cloud-config"
    echo "users:"
    echo "  - name: fedora"
    echo "    sudo: ALL=(ALL) NOPASSWD:ALL"
    echo "    shell: /bin/bash"
    echo "    ssh_authorized_keys:"
    echo "      - $(cat "$VM/vmkey.pub")"
    echo "packages: [folly, glog, fmt, double-conversion,"
    echo "  mesa-vulkan-drivers, vulkan-loader, mesa-dri-drivers, cage]"
    echo "package_update: true"
    echo "runcmd:"
    echo "  - touch /home/fedora/.cloud-init-done"
  } > "$VM/seed/user-data"
  printf 'instance-id: rngpu-vm\nlocal-hostname: rngpu-fedora\n' > "$VM/seed/meta-data"
  hdiutil makehybrid -iso -joliet -default-volume-name CIDATA \
    -o "$VM/seed.iso" "$VM/seed" >/dev/null
  cp /opt/homebrew/share/qemu/edk2-arm-vars.fd "$VM/efivars.fd"
  qemu-img resize "$VM/fedora42.qcow2" 12G || true
  echo "VM ready: dev/linux-vm.sh boot"
  ;;
boot)
  exec qemu-system-aarch64 -M virt -accel hvf -cpu host -smp 4 -m 4096 \
    -drive if=pflash,format=raw,readonly=on,file=/opt/homebrew/share/qemu/edk2-aarch64-code.fd \
    -drive if=pflash,format=raw,file="$VM/efivars.fd" \
    -drive file="$VM/fedora42.qcow2",if=virtio \
    -drive file="$VM/seed.iso",if=virtio,format=raw,readonly=on \
    -device virtio-gpu-pci -display none \
    -netdev user,id=n0,hostfwd=tcp::2222-:22 -device virtio-net-pci,netdev=n0 \
    -device virtio-keyboard-pci -device virtio-tablet-pci \
    -serial "file:$VM/console.log"
  ;;
push)
  # The package from dev/build-desktop-linux.sh: the binary finds its
  # bytecode and fonts in ../Resources.
  ssh "${SSH_OPTS[@]}" fedora@localhost 'rm -rf ~/rngpu && mkdir -p ~/rngpu'
  scp -r -P 2222 -i "$VM/vmkey" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null \
    dist/linux/rngpudesktop fedora@localhost:rngpu/
  ;;
bench)
  ssh "${SSH_OPTS[@]}" fedora@localhost 'bash -s' <<'GUEST'
set -e
sudo systemctl stop rngpu-cage 2>/dev/null || true
sudo pkill -f cage 2>/dev/null || true
sleep 1; sudo rm -f /tmp/shell.log
sudo systemd-run --unit=rngpu-cage --property=PAMName=login --property=TTYPath=/dev/tty1 \
  sh -c 'RNGPU_PROFILE=1 cage -- /home/fedora/rngpu/rngpudesktop/bin/rngpudesktop > /tmp/shell.log 2>&1'
sleep 8
PID=$(ps aux | grep '/home/fedora/rngpu/rngpudesktop/bin/rngpudesktop' | grep -v grep | grep -v 'sh -c' | awk '{print $2}' | head -1)
C0=$(sudo grep -c '^frame:' /tmp/shell.log); S0=$(awk '{print ($14+$15)/100}' /proc/$PID/stat)
sleep 20
C1=$(sudo grep -c '^frame:' /tmp/shell.log); S1=$(awk '{print ($14+$15)/100}' /proc/$PID/stat)
echo "fps: $(( (C1-C0)/20 ))"
echo "shell cpu: $(python3 -c "print(round(($S1-$S0)/20*100,1))")% (software rasterizer)"
awk '/VmRSS/{print "rss: " $2/1024 " MB"}' /proc/$PID/status
sudo grep '^frame:' /tmp/shell.log | tail -2
sudo systemctl stop rngpu-cage
GUEST
  ;;
ssh)
  exec ssh "${SSH_OPTS[@]}" fedora@localhost
  ;;
*)
  echo "usage: $0 {setup|boot|push|bench|ssh}" >&2
  exit 1
  ;;
esac

#!/bin/sh
set -eu

case "${1-}" in
    nvme) serial=iojourney-nvme ;;
    virtio) serial=iojourney-virtio ;;
    spdk-malloc) serial=iojourney-malloc ;;
    spdk-course) serial=iojourney-course ;;
    *) echo "Usage (inside the Linux guest): $0 nvme|virtio|spdk-malloc|spdk-course" >&2; exit 2 ;;
esac

fail() {
    echo "$*" >&2
    exit 1
}

disk=
for candidate in /sys/class/block/*; do
    name=${candidate##*/}
    [ -b "/dev/$name" ] || continue
    case "$1:$name" in
        nvme:nvme*n*) serial_path=$candidate/device/serial ;;
        spdk-*:nvme*n*)
            nqn_path=$candidate/device/subsysnqn
            [ -r "$nqn_path" ] || continue
            [ "$(cat "$nqn_path")" = "nqn.2026-12.io.journey:${1#spdk-}" ] || continue
            serial_path=$candidate/device/serial
            ;;
        virtio:vd*) serial_path=$candidate/serial ;;
        *) continue ;;
    esac
    [ -e "$candidate/partition" ] && continue
    [ -r "$serial_path" ] || continue
    [ "$(sed 's/[[:space:]]*$//' "$serial_path")" = "$serial" ] || continue
    [ -z "$disk" ] || fail "More than one disk has the lab serial $serial"
    disk=$candidate
done
[ -n "$disk" ] || fail "Cannot find the disposable lab disk with serial $serial"
device=/dev/${disk##*/}
[ -b "$device" ] || fail "No guest device node for $disk"
[ "$(cat "$disk/size")" = 32768 ] || fail "Expected a 16 MiB lab disk"
[ "$(cat "$disk/queue/logical_block_size")" = 4096 ] || fail "Expected 4096-byte sectors"
[ "$(cat "$disk/ro")" = 0 ] || fail "Lab disk is read-only"
case "$(cat "$disk/queue/write_cache")" in
    "write back") ;;
    *) fail "Expected a write-back device so fsync issues a Flush" ;;
esac
for child in "$disk"/*/partition "$disk"/holders/*; do
    [ ! -e "$child" ] || fail "Lab disk has partitions or holders"
done
dev_number=$(cat "$disk/dev")
awk -v dev="$dev_number" '$3 == dev { found = 1 } END { exit found }' /proc/self/mountinfo \
    || fail "Lab disk is mounted or mount status could not be checked"

printf '%s\n' "$device"

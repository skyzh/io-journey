#!/bin/sh
set -eu

case "${1-}" in
    nvme) serial=iojourney-nvme ;;
    virtio) serial=iojourney-virtio ;;
    *) echo "Usage (inside the Linux guest): $0 nvme|virtio [smoke|write-tail|verify-cut]" >&2; exit 2 ;;
esac

mode=${2:-smoke}
case "$mode" in
    smoke|write-tail|verify-cut) ;;
    *) echo "Unknown check: $mode" >&2; exit 2 ;;
esac

fail() {
    echo "$*" >&2
    exit 1
}

disk=
for candidate in /sys/class/block/*; do
    name=${candidate##*/}
    case "$1:$name" in
        nvme:nvme*n*) serial_path=$candidate/device/serial ;;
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

scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
case "$mode" in
    smoke)
        dd if=/dev/urandom of="$scratch/expected" bs=4096 count=1
        dd if="$scratch/expected" of="$device" bs=4096 count=1 oflag=direct conv=fsync
        dd if="$device" of="$scratch/actual" bs=4096 count=1 iflag=direct
        cmp "$scratch/expected" "$scratch/actual"
        printf '%s\n' "$serial: direct write, fsync, and byte-identical direct read passed"
        ;;
    write-tail|verify-cut)
        dd if=/dev/zero of="$scratch/empty" bs=4096 count=1
        cp "$scratch/empty" "$scratch/record"
        printf 'io-journey record 1\n' | dd of="$scratch/record" conv=notrunc
        if [ "$mode" = write-tail ]; then
            dd if="$scratch/record" of="$device" bs=4096 count=1 oflag=direct conv=fsync
            cp "$scratch/empty" "$scratch/tail"
            printf 'io-journey record 2\n' | dd of="$scratch/tail" conv=notrunc
            dd if="$scratch/tail" of="$device" bs=4096 count=1 seek=1 oflag=direct
            dd if="$device" of="$scratch/actual" bs=4096 count=1 skip=1 iflag=direct
            cmp "$scratch/tail" "$scratch/actual"
            printf '%s\n' "$serial: record 1 flushed; record 2 readable without Flush"
        else
            dd if="$device" of="$scratch/actual" bs=4096 count=1 iflag=direct
            cmp "$scratch/record" "$scratch/actual"
            dd if="$device" of="$scratch/actual" bs=4096 count=1 skip=1 iflag=direct
            cmp "$scratch/empty" "$scratch/actual"
            printf '%s\n' "$serial: record 1 recovered; unflushed record 2 absent"
        fi
        ;;
esac

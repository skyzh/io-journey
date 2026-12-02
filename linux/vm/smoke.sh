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

device=$(sh "$(dirname "$0")/find-disk.sh" "$1")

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

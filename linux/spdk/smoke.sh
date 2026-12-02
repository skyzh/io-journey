#!/bin/sh
set -eu

usage() {
    echo "Usage (inside the Linux guest): $0 SPDK_CHECKOUT malloc|course [expect-flush-error]" >&2
    exit 2
}

[ "$#" -ge 2 ] && [ "$#" -le 3 ] || usage
spdk=$1
case "$2:${3-}" in
    malloc:|course:|course:expect-flush-error) kind=$2 ;;
    *) usage ;;
esac
if [ "$(id -u)" -ne 0 ] || [ ! -e /dev/nvme-fabrics ]; then
    echo "Run in the disposable Linux guest as root with nvme-tcp loaded." >&2
    exit 1
fi
test -x "$spdk/build/bin/nvmf_tgt" && test -r "$spdk/scripts/rpc.py" || {
    echo "Build nvmf_tgt in the pinned SPDK checkout first." >&2
    exit 1
}
command -v nvme >/dev/null
command -v python3 >/dev/null
select_disk="$(dirname "$0")/../vm/find-disk.sh"
if [ "$kind" = course ]; then
    backing=$(sh "$select_disk" virtio)
fi

nqn=nqn.2026-12.io.journey:$kind
serial=iojourney-$kind
for existing in /sys/class/nvme/*/subsysnqn; do
    [ -r "$existing" ] || continue
    if [ "$(cat "$existing")" = "$nqn" ]; then
        echo "An initiator is already connected to $nqn." >&2
        exit 1
    fi
done

scratch=$(mktemp -d)
target=
connected=
cleanup() {
    if [ -n "$connected" ]; then
        nvme disconnect -n "$nqn" || true
    fi
    if [ -n "$target" ]; then
        kill "$target" 2>/dev/null || true
        wait "$target" 2>/dev/null || true
    fi
    rm -rf "$scratch"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

"$spdk/build/bin/nvmf_tgt" --no-huge --no-pci -s 256 -m 0x1 \
    -r "$scratch/target.sock" --wait-for-rpc &
target=$!
rpc() { python3 "$spdk/scripts/rpc.py" -s "$scratch/target.sock" -r 20 "$@"; }
rpc iobuf_set_options --small-pool-count 4096 --large-pool-count 256
rpc bdev_set_options -p 4095 -c 32
rpc framework_start_init
rpc nvmf_create_transport -t TCP -q 32 -m 2 \
    --iobuf-small-cache-size 16 --iobuf-large-cache-size 16
case "$kind" in
    malloc) rpc bdev_malloc_create -b LabBdev 16 4096 ;;
    course) rpc bdev_aio_create "$backing" LabBdev 4096 ;;
esac
rpc nvmf_create_subsystem "$nqn" -a -s "$serial"
rpc nvmf_subsystem_add_ns "$nqn" LabBdev
rpc nvmf_subsystem_add_listener "$nqn" -t tcp -a 127.0.0.1 -s 14420
nvme connect -t tcp -a 127.0.0.1 -s 14420 -n "$nqn"
connected=1
# connect returns after controller creation; wait for its namespace.
device=
for unused in 1 2 3 4 5; do
    device=$(sh "$select_disk" "spdk-$kind" 2>/dev/null) && break
    sleep 1
done
if [ -z "$device" ]; then
    sh "$select_disk" "spdk-$kind"
    exit 1
fi

dd if=/dev/urandom of="$scratch/expected" bs=4096 count=1
dd if="$scratch/expected" of="$device" bs=4096 count=1 oflag=direct
if [ "${3-}" = expect-flush-error ]; then
    if LC_ALL=C nvme flush "$device" >"$scratch/flush.log" 2>&1; then
        cat "$scratch/flush.log"
        echo "Flush unexpectedly succeeded." >&2
        exit 1
    fi
    cat "$scratch/flush.log" >&2
    if ! grep -Eq '^NVMe status: Internal Error:.*\(0x6\)$' "$scratch/flush.log"; then
        echo "Expected an NVMe Internal Error completion." >&2
        exit 1
    fi
    echo 'SPDK course: Flush failed at the initiator; check the host trace for the backing error.'
else
    nvme flush "$device"
    dd if="$device" of="$scratch/actual" bs=4096 count=1 iflag=direct
    cmp "$scratch/expected" "$scratch/actual"
    echo "SPDK $kind: direct write, Flush, and byte-identical read passed"
fi

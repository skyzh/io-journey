#!/bin/sh
set -eu

usage() {
    echo "Usage (inside the Linux guest): $0 none|mq-deadline randread|randwrite|randrw 1|16" >&2
    exit 2
}

[ "$#" = 3 ] || usage
case "$1" in none|mq-deadline) policy=$1 ;; *) usage ;; esac
case "$2" in randread|randwrite|randrw) workload=$2 ;; *) usage ;; esac
case "$3" in 1|16) depth=$3 ;; *) usage ;; esac

device=$(sh "$(dirname "$0")/find-disk.sh" nvme)
scheduler=/sys/class/block/${device##*/}/queue/scheduler
previous=$(sed -n 's/.*\[\([^]]*\)\].*/\1/p' "$scheduler")
[ -n "$previous" ] || { echo "Cannot identify the guest's active scheduler" >&2; exit 1; }

available=$(tr -d '[]' < "$scheduler")
case " $available " in
    *" $policy "*) ;;
    *) echo "Guest schedulers: $available. Cannot select $policy." >&2; exit 1 ;;
esac
if ! command -v fio >/dev/null || ! fio --enghelp=libaio >/dev/null 2>&1; then
    echo "Install fio with the Linux AIO engine (libaio) before running this check." >&2
    exit 1
fi
trap 'exit 130' INT
trap 'exit 143' TERM
trap 'printf "%s\n" "$previous" > "$scheduler"' EXIT
printf '%s\n' "$policy" > "$scheduler"
[ "$(sed -n 's/.*\[\([^]]*\)\].*/\1/p' "$scheduler")" = "$policy" ]

# Initialize the same span before each measurement; keep this outside fio timing.
dd if=/dev/zero of="$device" bs=1048576 count=4 oflag=direct conv=fsync status=none
fio --name="$policy-$workload-d$depth" --filename="$device" \
    --ioengine=libaio --direct=1 --bs=4096 --iodepth="$depth" --numjobs=1 \
    --rw="$workload" --rwmixread=70 --randseed=17 --randrepeat=1 \
    --size=4m --io_size=4m --invalidate=0 --disk_util=0 \
    --eta=never --output-format=json

# Put the course device behind a VM disk

The ublk lab sends Linux block requests straight to the course device.
Here, a Linux guest uses its own NVMe or virtio-blk driver. QEMU turns
those requests into Network Block Device (NBD) messages over a local
Unix socket. The supplied export translates each message into a
request to the same Rust queue and simulated flash translation layer
you met in the main chapters.

```text
guest Linux NVMe or virtio-blk driver
    → QEMU device → Unix-socket NBD → Rust queue → FTL → simulated NAND
```

Use a macOS or Linux host with Rust and QEMU, and a disposable Linux
guest that already boots in QEMU. The guest needs the NVMe or virtio-blk
driver, root access, and a `dd` with direct I/O and `conv=fsync`.
The host and guest can use different operating systems. Keep the guest
boot disk separate from the 16 MiB lab disk. The export holds its data
in host RAM.

## Check your VM first

Confirm the QEMU executable for your guest architecture is on the
host. Use the matching command:

```sh
qemu-system-aarch64 --version  # ARM64 guest
qemu-system-x86_64 --version   # x86-64 guest
```

If the executable is missing, install QEMU before continuing. Boot
the disposable Linux guest with its usual arguments, confirm you can
run commands as root, then shut it down. Keep that boot command for
the next step. From the course checkout, confirm you have the script
for this revision with `test -r linux/vm/smoke.sh && test -r linux/vm/find-disk.sh`.

## Write, flush, and read

In a host terminal, from the course checkout, start the export in a
new private directory:

```sh
lab=$(mktemp -d /tmp/io-journey-vm.XXXXXX)
printf 'Lab directory: %s\n' "$lab"
cargo xtask vm "$lab"
```

This uses the supplied queue, FTL, and NAND implementations. After
completing Chapter 2, you can instead start a fresh export with
`cargo xtask vm learner "$lab"` to run the same guest check on your
own code. No later chapters are needed. The listening line identifies
the active implementation. Append either recovery flag to this learner
command for the corresponding check below:

```sh
cargo xtask vm learner "$lab" --recover-on-disconnect
cargo xtask vm learner "$lab" --persistent
```

When you see `Listening on`, use the printed value of `lab` in the
terminal where you launch QEMU. Add the following arguments to your
usual boot arguments:

```sh
-drive "if=none,id=course,file=nbd+unix:///?socket=$lab/nand.sock,format=raw,cache=writeback" \
-device nvme,drive=course,serial=iojourney-nvme,logical_block_size=4096,physical_block_size=4096
```

Use the following device argument for a second run with virtio-blk.
Give each controller its own fresh export if you want to start both
runs from empty flash.

```sh
-device virtio-blk-pci,drive=course,serial=iojourney-virtio,logical_block_size=4096,physical_block_size=4096
```

Leave the lab drive out of any QEMU snapshot or overlay so writes reach
the export. The guest kernel may probe it at boot.

Copy `linux/vm/` from this checkout into the guest. From that
directory, run the guest check as root with `nvme` or `virtio`:

```sh
sh smoke.sh nvme
```

The script finds the lab disk by serial and checks its geometry and
write-cache mode before touching it. It writes one 4 KiB block, calls
`fsync`, and compares a direct read with the original bytes. With NVMe
you should see:

```text
iojourney-nvme: direct write, fsync, and byte-identical direct read passed
```

In the host terminal, find the completed `write LBA 0`, then the
completed `flush`, then the completed `read LBA 0`. Boot or shutdown
can generate extra reads or flushes. The write reaches simulated NAND
and updates its mapping. Flush takes a recoverable copy of those pages
and that mapping in RAM. The read follows the new mapping to the
programmed page.

## Keep the flushed prefix after a cut

Start a fresh export with `--recover-on-disconnect` after the directory
argument. Boot a guest on that socket with either device argument.
Inside the guest, run:

```sh
sh smoke.sh nvme write-tail
```

Record 1 is written and flushed. Record 2 is written in the next block
and read back while the export is still connected. After the script
prints `record 2 readable without Flush`, abruptly terminate **only
the QEMU process you launched for this disposable guest**. A clean
shutdown can issue another Flush and commit the tail. Leave the host
export running. It should print `Reopened the last flushed RAM image
after disconnect`.

Start a new guest on the same socket and run:

```sh
sh smoke.sh nvme verify-cut
```

The first block contains record 1 and the next block reads as zero.
The host process reopened its in-memory checkpoint when QEMU
disconnected. Restarting the export process would discard that RAM
image. Use `virtio` in place of `nvme` for the virtio-blk run.

## Restart the export process

Use `--persistent` instead of `--recover-on-disconnect` to put the
last flushed checkpoint in a file. Choose a new private directory on
a disk-backed filesystem:

```sh
lab=$(mktemp -d "$HOME/io-journey-persist.XXXXXX")
cargo xtask vm "$lab" --persistent
```

Boot the disposable guest with that socket and run
`sh smoke.sh nvme write-tail` as before. Wait for record 2 to be
readable and for `Synced flash.img and its directory` in the host
trace. Abruptly stop your QEMU process before it shuts the disk down.
Then press Ctrl-C in the host export terminal. Remove the stale
`nand.sock` from the private directory if present, and rerun the same
host command with the same `lab`. Keep `flash.img`. Wait for `Loaded the last flushed flash.img`
and boot a new guest. Run `sh smoke.sh nvme verify-cut` there.

For NVMe, a successful check prints:

```text
iojourney-nvme: record 1 recovered; unflushed record 2 absent
```

The new process can read record 1 and sees zeros where the unflushed
record 2 had been. On Flush, the export writes both programmed NAND
pages and the FTL map to a new file, syncs it, renames it over
`flash.img`, and syncs the directory before replying. An incomplete
or invalid image stops startup. A backing-store error fails Flush
at the guest boundary, so the caller cannot count it as a durability
acknowledgment. This check covers process restart on the host
filesystem. The guest's RAM and the old export process are gone.

The export handles one client through a single-slot Chapter 2 queue.
It submits and completes one request before reading the next message,
so the learner's dispatch policy has no batch to choose from and does
not run here. The guest can submit at a higher queue depth without
increasing the exporter's concurrency.
This lab demonstrates the driver, queue, and Flush boundaries. See
[host block scheduling](02a-scheduler.md) and the [ublk lab](linux-ublk.md)
for queue comparisons.

## Compare guest NVMe schedulers

On a guest that offers both `none` and `mq-deadline`, compare them
with the same short random job at queue depths 1 and 16. Use the NVMe
arguments from this lab, and install fio with the Linux AIO engine in
the guest. Load the guest's `mq-deadline` module first if your kernel
builds it as a module.

For each policy, workload, and depth, start a fresh export and boot
the same guest configuration. From the guest scripts' directory,
run one case at a time as root:

```sh
sh scheduler.sh none randread 16 > none-randread-d16.json
# Boot on a fresh export before running the other policy.
sh scheduler.sh mq-deadline randread 16 > mq-deadline-randread-d16.json
```

Repeat each pair with `randwrite` and `randrw` and at depth 1. The
script prewrites the same 4 MiB range before timing, then runs 4 MiB
of aligned 4 KiB I/O with a fixed seed. The mixed job requests 70%
reads. The script restores the guest's previous scheduler on exit.
Use the same VM, vCPUs, QEMU cache settings, and backend log
redirection for every case.

Compare `jobs[0].iodepth_level` to check achieved depth. Read
`read.bw_bytes` and `write.bw_bytes` for throughput by direction, and
`read.clat_ns.percentile` and `write.clat_ns.percentile` for p99
completion latency. A direction with zero I/Os has no p99. At depth 1
there is very little outstanding work to reorder. At depth 16 Linux
can have more work to choose from, but the Rust export still completes
one request at a time. Record throughput and p99 for each direction.
Call out ties and cases where one policy improves bandwidth but raises
latency. Repeat close pairs. These short VM runs measure this guest
and backend together. Use the separate cut check for durability.

For example, in one ARM64 guest run with QEMU 10.2.1, Linux 7.0
and fio 3.41, both depth-16 random read jobs had about 98.5% of their
I/Os in fio's depth-16 bucket. Read bandwidth was about 13 MiB/s
with either policy. Read p99 completion latency was 6.98 ms with
`none` and 5.93 ms with `mq-deadline`. Repeat the pair to see
whether its p99 difference persists in your guest. In the depth-16
mixed runs, `none` reached 8.76 MiB/s reads and 3.86 MiB/s writes,
versus 8.44 and 3.72 MiB/s with `mq-deadline`. The corresponding read
and write p99 values were lower with `mq-deadline` (7.24 and 7.18 ms)
than with `none` (7.77 and 7.50 ms).

Shut down the guest, stop the export with Ctrl-C, and remove its stale
socket if present. Keep the private directory and `flash.img` to reopen
a persistent export. If you want to discard the lab, remove the generated
files and its directory.

[QEMU NVMe devices](https://www.qemu.org/docs/master/system/devices/nvme.html) ·
[QEMU NBD block driver](https://www.qemu.org/docs/master/system/qemu-block-drivers.html#network-block-device-nbd)

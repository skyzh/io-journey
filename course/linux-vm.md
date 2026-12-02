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
for this revision with `test -r linux/vm/smoke.sh`.

## Write, flush, and read

In a host terminal, from the course checkout, start the export in a
new private directory:

```sh
lab=$(mktemp -d /tmp/io-journey-vm.XXXXXX)
printf 'Lab directory: %s\n' "$lab"
cargo run --bin vm-block-export -- "$lab"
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

Copy `linux/vm/smoke.sh` from this checkout into the guest. Run it
there as root with `nvme` or `virtio`:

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

The export handles one client and completes one request at a time.
This lab demonstrates the driver, queue, and Flush boundaries. See
[host block scheduling](02a-scheduler.md) and the [ublk lab](linux-ublk.md)
for queue comparisons.

Shut down the guest, stop the export with Ctrl-C, then remove its socket
and private directory on the host.

[QEMU NVMe devices](https://www.qemu.org/docs/master/system/devices/nvme.html) ·
[QEMU NBD block driver](https://www.qemu.org/docs/master/system/qemu-block-drivers.html#network-block-device-nbd)

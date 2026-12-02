# Linux labs

The main chapters run on macOS or Linux. These optional labs use
Linux interfaces. Run a lab with the supplied implementation first
or select its `learner` command after completing the chapter it builds
on.

The ublk, FUSE, and append labs use a root shell on Linux. See
[mounted labs](START.md#mounted-labs) in Setup. The VM lab runs its export
on a macOS or Linux QEMU host and runs the check as root in a Linux guest.

| Lab | Builds on | What the real system adds |
| --- | --- | --- |
| [Use your queue from Linux](linux-ublk.md) | [2. Blocks in flight](02-queue.md) | The simulated device under Linux ublk, with ext4 recovery and a mixed random read/write fio comparison |
| [Mount your filesystem](linux-filesystem.md) | [3. Blocks to files](03-filesystem.md) | The course journal behind a FUSE mount, on a disk image and then on the course FTL and queue through ublk |
| [Append on a real kernel](linux-append.md) | [4. Efficient application I/O](04-append.md) | The append engine on Linux `io_uring`, compared on ext4 and the course FUSE filesystem, with a power cut and recovery |
| [Put the course device behind a VM disk](linux-vm.md) | [2. Blocks in flight](02-queue.md) | A standard guest NVMe or virtio-blk driver forwards requests to the course device through QEMU |
| [Send NVMe/TCP requests through SPDK](linux-spdk.md) | [Virtual disk lab](linux-vm.md) | A guest-local SPDK target exports the disposable course disk over NVMe/TCP |

See the [virtual-device follow-ups](planned-labs.md) for the scheduler, restart, and SPDK checks.

# Send NVMe/TCP requests through SPDK

The [virtual disk lab](linux-vm.md) gives the guest a course-backed
virtio disk. This lab adds an SPDK target inside that same Linux guest.
The Linux NVMe/TCP initiator connects to it over loopback.

```text
Linux NVMe/TCP initiator → loopback → SPDK target → SPDK AIO bdev
    → guest virtio disk → QEMU → Unix-socket NBD → course queue → FTL
```

Run in a disposable Linux guest, as root. Use an active loopback
interface and kernel support for `nvme-tcp`, plus `nvme-cli`,
Python 3, and a `dd` with direct I/O. The verification used SPDK
v26.09, DPDK 26.03.0, QEMU 10.2.1, and ARM64 Linux 7.0. The
target uses one guest core, 256 MiB of memory, and no hugepages
or PCI access. Leave guest core 0 and loopback port 14420 available.
The scripts need an initialized NVMe host NQN, which `nvme-cli`
normally provisions under `/etc/nvme/`.

## Prepare the target

In the guest, get the pinned SPDK source and follow the
[SPDK build prerequisites](https://spdk.io/doc/getting_started.html)
for your distribution. Build the NVMe-oF target with TCP and the
AIO bdev. On Ubuntu, after installing the build prerequisites and
`libisal-dev`, use:

```sh
git clone --branch v26.09 --recurse-submodules https://github.com/spdk/spdk.git
cd spdk
./configure --with-shared --with-isal=/usr --without-isal-crypto \
    --without-vhost --without-virtio --without-rdma --without-uring \
    --without-nvme-cuse --without-fsdev --without-golang \
    --disable-tests --disable-unit-tests --disable-examples
make -j2
```

Immediately after the build, set the path to the SPDK checkout and
make its built libraries visible before running the target. Repeat
this block after a guest reboot or in a new guest shell. Replace the
example path with the directory you cloned:

```sh
spdk=/absolute/path/to/spdk
export LD_LIBRARY_PATH="$spdk/build/lib:$spdk/dpdk/build/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
```

Load `nvme-tcp` if it is a module in your guest. Confirm the target
runs with `"$spdk/build/bin/nvmf_tgt" --help`. The lab script uses its
own private RPC socket and a TCP listener bound to `127.0.0.1` only.

## Check the transport, then the course device

Copy `linux/spdk/` and `linux/vm/` from this checkout into the guest,
preserving their positions under `linux/`. From the course checkout
or its copy in the guest, run:

```sh
sh linux/spdk/smoke.sh "$spdk" malloc
```

This creates a 16 MiB malloc bdev. The script opens its NVMe/TCP
namespace, writes one 4 KiB block, sends NVMe Flush, and compares a
direct read with the written bytes. Look for
`SPDK malloc: direct write, Flush, and byte-identical read passed`.
This step checks the initiator and target before you add the course
device.

Start the host export and boot the guest with the **virtio-blk**
arguments from the [virtual disk lab](linux-vm.md#write-flush-and-read).
In the guest, run:

```sh
sh linux/spdk/smoke.sh "$spdk" course
```

SPDK's AIO bdev opens the validated disposable virtio disk. It does
the block I/O and calls `fsync` when the initiator sends Flush. QEMU
forwards the request to the Rust export. Look for
`SPDK course: direct write, Flush, and byte-identical read passed`
in the guest and a write, Flush, and read in the export trace.

## Observe a failed Flush

For this check, use a **new** private directory for a
[persistent export](linux-vm.md#restart-the-export-process). After
the exporter starts listening and before starting QEMU, create a
directory where the exporter would publish its checkpoint file:

```sh
mkdir "$lab/flash.img"
```

Boot the guest with the same virtio arguments and run:

```sh
sh linux/spdk/smoke.sh "$spdk" course expect-flush-error
```

The direct write succeeds. The host cannot rename its checkpoint over
the directory, so the next Flush fails. Look for these two diagnostics
from the same run:

| Where | Expected diagnostic |
| --- | --- |
| Host export | `device error: Is a directory (os error 21)` |
| Guest initiator | `NVMe status: Internal Error ... (0x6)` |

The script requires the NVMe completion status. Match it with the
host error to confirm the backing-file cause.

The script disconnects its controller and stops its SPDK target when
it exits. Shut down the disposable guest and stop the host exporter.
Remove the temporary `flash.img` directory from the failed-Flush run
before discarding that lab directory.

[SPDK NVMe-oF target guide](https://spdk.io/doc/nvmf.html) ·
[SPDK AIO bdev guide](https://spdk.io/doc/bdev.html#bdev_config_aio)

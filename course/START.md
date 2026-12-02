# Set up your environment

Run the reference demo and the focused learner checks on macOS or
Linux. The mounted labs use the real Linux block and I/O interfaces
and need a Linux guest or machine.

## Get the course

Open a terminal with Git, Rust, Cargo, and Bash.

```sh
git --version
rustc --version
cargo --version
bash --version
```

Clone the course and enter the checkout. If you already cloned it, open
that checkout instead.

```sh
git clone https://github.com/skyzh/io-journey.git
cd io-journey
```

Run the demo and focused checks as an ordinary user. Cargo uses its
normal cache and build directories on disk. These checks use the
standard library and run offline.

## Run the reference demo

```sh
cargo xtask demo
```

Find the two acknowledged records, the visible unflushed record, and
the two records that survive the cuts.

To see the full storage stack before implementing it, run
`cargo xtask capstone`. This also exercises the mock I/O ring,
write-back cache, journal, and host scheduler with supplied code.
See [the capstone](04-append.md#run-the-whole-stack) for the output
from its two simulated cuts.

## Test your own implementation

From a fresh checkout, run `cargo xtask test` once. The starter stops
in the first NAND exercise and reports:

```text
NAND to SSD · Read, program, and erase NAND
implement NAND page programming
```

Begin at [Chapter 1’s NAND check](01-ftl.md#implement-the-nand-operations).
Rerun `cargo xtask test` to find the first unfinished checkpoint, or
pass a stage directly to `cargo xtask learner` after an edit.

| Chapter | Focused stages in order | Features selected by the checks |
| --- | --- | --- |
| [1. NAND to SSD](01-ftl.md) | `nand`, `map`, `collect`, `check` | `learner-nand`, then `learner` |
| [2. Blocks in flight](02-queue.md) | `admit`, `order`, `flush`, `dispatch`, `scheduler` | `learner-queue`, then `learner-scheduler` |
| [3. Blocks to files](03-filesystem.md) | `cache`, `commit`, `replay` | `learner-cache`, then `learner-journal` |
| [4. Efficient application I/O](04-append.md) | `receipt`, `completions`, `ack` | `learner-append` |

Keep editing in this one checkout. The checks select learner code
under `course/learner/`, and later chapters build on the modules
you completed earlier. `cargo xtask demo` and
`cargo xtask test reference` use the supplied implementation.

If you used the old per-chapter checkpoint command, switch to
the focused `cargo xtask learner` checks from this checkout.

In Chapter 4, the focused receipt, mock completion, and acknowledgment
checks run offline on either platform. Run the completed stack after
Chapter 4.

```sh
cargo xtask capstone learner
```

The app checks aligned reads, writes, and mixed I/O. It sees three log
records before a simulated cut and recovers the two it acknowledged
after sync. A second cut interrupts the journal before the commit
marker becomes durable. `cargo xtask test` runs the full sequence of focused checks
and finishes with the same recovery run.

## Run the Linux labs

The main chapters don't need Linux. The optional
[Linux labs](linux-labs.md) use Linux interfaces. The [VM disk lab](linux-vm.md)
runs QEMU on a macOS or Linux host, with a root shell inside the Linux guest.

Use a Linux machine, a remote Linux server, or a Linux VM with the
kernel features each lab needs. OrbStack is one VM environment tested
for the mounted labs. Open the course checkout in your Linux shell.

### Mounted labs

Run the mounted commands from the checkout in a root Linux shell.
The runners use private mount namespaces and fresh, disk-backed
Cargo caches. Give the build access to the Cargo registry or a
configured mirror, starting with the first lab after Chapter 2. If you
use a mirror, add its source settings to the checkout's
`.cargo/config.toml` so the mounted runners can read them.
The lab instructions list the required kernel devices and tools.
The queue and append benchmarks keep their captures in `/dev/shm`.

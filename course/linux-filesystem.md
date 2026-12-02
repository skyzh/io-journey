# Linux lab: mount your filesystem

This side chapter runs the journaled filesystem from
[Blocks to files](03-filesystem.md) under Linux, so ordinary programs can
use it. It needs a Linux machine or VM and a root shell. The main course
doesn't depend on it.

The adapter uses direct I/O for opened files. A write goes straight
to the journal's write path, and file or directory `fsync` makes the
corresponding changes durable at the backing device's flush boundary.
The FUSE `flush` callback on close does no sync. See
[where the cache sits](03-filesystem.md#where-the-cache-sits) for how
this path differs from the portable capstone.

## Run the lab

Use the [FUSE prerequisites](https://github.com/skyzh/io-journey/blob/main/linux/fuse/README.md).
From the checkout in the [root Linux shell](START.md#mounted-labs), run
both backends.

```sh
cargo xtask fuse image learner
cargo xtask fuse ublk learner
```

The first command uses the learner journal on a disk-backed image. The
second uses the same journal with the learner FTL and queue behind
ublk. The lab supplies the application workload. Follow its acknowledged
append and then the replacement.
The open descriptor still sees the earlier file through the
rename. The recovered name points to the complete replacement
and the final inspection finds two allocated data blocks.

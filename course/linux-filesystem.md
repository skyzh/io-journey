# Linux lab: mount your filesystem

This side chapter runs the journaled filesystem from
[Blocks to files](03-filesystem.md) under Linux, so ordinary programs can
use it. It needs a Linux machine or VM and a root shell. The main course
doesn't depend on it.

The adapter opens files in direct-I/O mode. A write reaches the
journal, which submits copy-on-write data blocks and updates its live
metadata in memory. File `fsync` commits data and length under the
file's already durable name. Root-directory `fsync` publishes the
current names and their contents, including newly created or renamed
files. The FUSE `flush` callback on close does no sync. See
[where the cache sits](03-filesystem.md#where-the-cache-sits) for the
portable capstone's cache path.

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
The workload syncs the directory after creating the log and again
after replacing it. The earlier open descriptor still sees the old
file through the rename. An unsynced append or truncate changes the
live block pointers or length, and its data can already reach the
backing store. Reopen uses the last committed pointers and length, so
the tail and truncate disappear. The final inspection finds the
complete replacement with two allocated data blocks.

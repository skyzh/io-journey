# Planned labs

The [guest NVMe scheduler comparison](linux-vm.md#compare-guest-nvme-schedulers)
is available in the virtual disk lab.

- **SPDK (TBD).** Start with an SPDK malloc block device behind its
  NVMe-over-TCP target. The course-backed version still needs an
  adapter to send reads, writes, and Flush to the course device and
  propagate failures back to the initiator.

The virtual disk lab also checks [export process restart](linux-vm.md#restart-the-export-process).

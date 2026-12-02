# Planned labs

The [guest NVMe scheduler comparison](linux-vm.md#compare-guest-nvme-schedulers)
is available in the virtual disk lab.

- **SPDK (TBD).** Start with an SPDK malloc block device behind its
  NVMe-over-TCP target. The course-backed version still needs an
  adapter to send reads, writes, and Flush to the course device and
  propagate failures back to the initiator.
- **Backend process restart (TBD).** The virtual disk lab recovers
  from a flushed RAM checkpoint. Recovery after stopping the export
  process needs a persistent image for both the NAND data and its
  mapping.

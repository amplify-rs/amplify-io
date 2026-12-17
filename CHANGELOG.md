Change Log
==========

## Unreleased

- Added `no_std` I/O traits (`traits::{Read, BufRead, Write, Seek, SeekFrom,
  Take}`), `ErrorKind`, `StaticIoError`, `Cursor`, `Repeat`, `repeat`, and
  `StdIo`, and lifted `IoError`, `NullIo`, `ReadCounter`, `WriteCounter`,
  `IoCounter`, `IoPair`, and `JoinIoError` to `core` (`CursorDeque` to `alloc`).
- Added `CursorDeque::with_write_limit` to reject writes beyond a chosen
  end position before copying or allocating.
- Removed allocations from reservation failure handling. Invalid UTF-8 now
  preserves the cursor position, including across deque boundaries.
- Stabilized `IoError` equality, ordering and hashing for mutable payloads
  by sharing a comparison key captured at conversion.
- Bounded vectored counter batches and protected repeating reader constructors
  against unbounded bulk reads. Added `ReadCounter::repeat_with_count`.
- Documented shared-handle accounting limits and corrected the WASI test
  configuration and documentation links for reduced feature sets.


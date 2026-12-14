# `amplify_io`

Zero-dependency I/O adapters, byte counters, stream splitting, and deque cursor
helpers for the Rust Amplify family.

## Features

- `alloc`: provides `AsDequeRef` and `AsDequeMut` traits over `VecDeque`.
- `std` (default): enables `alloc` plus `IoError`, `SplitIo`, `IoPair`,
  `StreamReader`, `StreamWriter`, `NullIo`, `ReadCounter`, `WriteCounter`,
  `IoCounter`, and `CursorDeque`.

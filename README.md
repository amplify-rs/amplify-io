# `amplify_io`

Zero-dependency I/O adapters, byte counters, stream splitting, and deque cursor
helpers for the Rust Amplify family.

## Features

- `alloc`: provides `AsDequeRef` and `AsDequeMut` traits over `VecDeque`.
- `std` (default): enables `alloc` plus `IoError`, `SplitIo`, `IoPair`,
  `StreamReader`, `StreamWriter`, `NullIo`, `ReadCounter`, `WriteCounter`,
  `IoCounter`, and `CursorDeque`.

## Bounded I/O

Use `Read::take` to bound input and `CursorDeque::with_write_limit` to cap
the end position of writes, including any zero-filled gap after a seek.

```rust
use std::collections::VecDeque;
use std::io::{ErrorKind, Read, Write};

use amplify_io::{CursorDeque, ReadCounter};

let mut input = ReadCounter::repeat(b'x');
let mut output = CursorDeque::with_write_limit(VecDeque::new(), 8);
output.set_position(4);
std::io::copy(&mut input.by_ref().take(4), &mut output).unwrap();
assert_eq!(input.count(), 4);
assert_eq!(output.write(b"!").unwrap_err().kind(), ErrorKind::FileTooLarge);
assert_eq!(output.into_inner(), *b"\0\0\0\0xxxx");
```

- `ReadCounter::zeros`, `repeat`, and `repeat_with_count` reject direct
  `read_to_end` and `read_to_string` calls. Use these constructors for
  repeating bytes. Generic wrappers cannot infer that a source is infinite.
- Counters track transfers through the adapter. Shared handles and OS
  descriptors can perform I/O outside the counter. Vectored operations can
  make partial progress, so retry with the remaining slices.
- `IoError` captures a comparison key when wrapping a custom error. Clones
  share the key even if the error's displayed message later changes.

See [SECURITY.md](SECURITY.md) for allocation, accounting and socket limits.

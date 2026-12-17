# Security

`amplify_io` provides zero-dependency I/O adapters, byte counters, stream
splitting helpers, and `VecDeque`-backed cursors. It enforces
`#![forbid(unsafe_code)]` and has no external runtime or build dependencies.

Forbidding `unsafe` in this crate does not guarantee the absence of logic bugs,
resource exhaustion, or OS-level failures, nor does it establish application
memory, file-descriptor, or execution-time budgets. Applications processing
untrusted I/O or seek offsets must impose appropriate resource limits.

## Byte counters (`ReadCounter`, `WriteCounter`, `IoCounter`)

- **64-bit accounting**: Byte counts are tracked as private `u64` fields,
  preventing 4 GiB overflow on 32-bit targets and ensuring counts only change
  through I/O operations, `reset*()`, or explicit constructors (`with_count` /
  `with_counts`).
- **Overflow protection**: Arithmetic overflow past `u64::MAX` is reported as
  `io::ErrorKind::OutOfMemory` rather than panicking or wrapping. `BufRead::fill_buf`
  checks for remaining counter capacity before calling the inner reader so it
  does not perform unnecessary blocking I/O once maxed out.
- **Validation of inner `Read`/`Write` implementations**: Counters reject inner
  implementations that report more bytes than the requested buffer slice or
  vectored total, or non-zero bytes on empty buffers, with
  `io::ErrorKind::InvalidData`. After skipping leading empty buffers, counters
  check and forward at most 64 slices per call. This bounds repeated scans
  when the underlying reader or writer processes only one slice at a time.
  If the batch length overflows or exceeds the counter's remaining range,
  the counter falls back to a single bounded slice.
- **Accounting scope**. Only bytes transferred through the adapter are
  counted. Mutable accessors, shared references returned by `as_reader()`,
  `as_writer()`, `as_stream()` or `AsRef`, and OS descriptor or socket traits
  may permit direct I/O. For example, `&TcpStream` implements both `Read` and
  `Write`. Do not use counts alone to enforce a quota across aliases.
- **Infinite input**. Counters created with `ReadCounter::repeat`,
  `repeat_with_count` or `zeros` return `OutOfMemory` immediately from
  `read_to_end` and `read_to_string`, preserving the destination and count.
  The guard survives pairing via `IoCounter::from_counters`, splitting and
  rejoining. Generic constructors such as `with` and `with_count` use scalar
  reads for bulk operations. They also reject directly wrapped `io::Repeat`
  and `&mut io::Repeat` on a best-effort basis using the compiler's diagnostic
  type names, which can coincide for unrelated types. This cannot detect
  arbitrary infinite streams or see through other adapters. Prefer the
  dedicated constructors and use `Read::take` before reading unknown sources
  to EOF or copying.

## `CursorDeque` and `AsDequeMut`

- **Checked positions and fallible allocation**: `CursorDeque::write` and
  `CursorDeque::write_vectored` validate `u64` addition and `usize::try_from`
  bounds before touching the underlying buffer, returning
  `io::ErrorKind::InvalidInput` on overflow or unaddressable positions. Growth
  uses `try_reserve`. Failed reservations for the deque and bulk read
  destinations convert to `io::ErrorKind::OutOfMemory` without allocating
  an error payload. Empty writes return `Ok(0)` without allocating or resizing.
- **Saturating consumption**: `BufRead::consume` uses `u64::saturating_add` to
  prevent debug panics or release wrap-around near `u64::MAX`.
- **Untrusted seek offsets**: Seeking past the end of a `CursorDeque` is
  permitted (matching `std::io::Cursor`), and a subsequent non-empty write
  zero-pads the gap up to the seek position. For untrusted offsets, use
  `CursorDeque::with_write_limit(inner, limit)`. A representable write end
  past the limit returns `FileTooLarge` before cloning, allocating, padding,
  or modifying the buffer. The limit does not restrict existing data, spare
  capacity, direct mutations via `get_mut()`, or reads. `new` and `default`
  leave the write end unrestricted.
- **Copy-on-Write cloning**: `AsDequeMut` implementations for `Rc<VecDeque<T>>`,
  `Arc<VecDeque<T>>`, and `Cow<'_, VecDeque<T>>` clone the entire buffer on
  mutation when shared or borrowed. `CursorDeque` validates empty and
  out-of-bounds writes before invoking `as_deque_mut()`. A valid write may
  trigger an infallible allocation during cloning before `try_reserve` runs.
  Use an owned deque for predictable reservation failure handling.
- **Invalid UTF-8**. `CursorDeque::read_to_string` validates both deque slices
  and any character spanning their boundary before appending. Invalid input
  leaves the cursor position and destination unchanged.

## Stream splitting (`SplitIo`, `StreamReader`, `StreamWriter`, `IoPair`)

- **File descriptor duplication**: `TcpStream::split` and `UnixStream::split`
  duplicate the OS socket descriptor via `try_clone()`, consuming two file
  descriptors per split stream until one half is dropped or rejoined. Under
  tight `RLIMIT_NOFILE` limits this halves maximum concurrent split connections
  and may fail with `EMFILE` (returned inside `SplitIoError` with the original
  stream preserved).
- **Drop and shutdown semantics**: Dropping `StreamWriter` while `StreamReader`
  remains alive does not close the socket or send a TCP FIN because the peer
  descriptor stays open. Call `writer.as_stream().shutdown(Shutdown::Write)`
  explicitly when half-closing the write direction.
- **Not a capability boundary**: `StreamReader` and `StreamWriter` are ergonomic
  directional handles, not security isolation boundaries. Both expose
  `as_stream()`, `AsRef<S>`, and OS descriptor traits (`AsFd`/`AsRawFd` on Unix
  and WASI; `AsSocket`/`AsRawSocket` on Windows), allowing callers with either
  half to read, write, shut down, or change shared open-file-description flags
  such as `O_NONBLOCK`. Do not hand a split half to untrusted code assuming
  read-only or write-only enforcement.
- **`try_join` origin checks**: Stateful split implementations (`TcpStream`,
  `&TcpStream`, `UnixStream`, `&UnixStream`, and `IoCounter` wrapping them)
  verify that both halves came from the same `split()` call. Stateless pair
  implementations (`(R, W)`, `IoPair<R, W>`, `NullIo`) accept any halves of the
  matching types.

## `IoError`

- `IoError` stores bare `ErrorKind` and raw OS error codes inline without heap
  allocation, and shares custom `std::io::Error` values behind `Arc` so `Clone`
  is O(1) and lossless, `raw_os_error()` is preserved across round-trips, and
  `Error::source()` is forwarded.
- Equality, ordering and hashing use a shared immutable snapshot of the custom
  error's `Display` text and optional inner `Debug` text. Changing a payload's
  state cannot invalidate an existing collection key. Formatting the wrapper
  still uses the live error. Conversion runs the payload's formatters once
  each and retains space proportional to their output, so bound the size of
  custom diagnostics that incorporate untrusted data.

## Feature and platform boundaries

- Default features: `std` (which implies `alloc`).
- `--no-default-features --features alloc`: `no_std` + `alloc`, providing core
  I/O traits, `Cursor`, `CursorDeque`, `AsDequeRef`, `AsDequeMut`, counters,
  `IoError::new` custom payloads (with `Arc` when `target_has_atomic = "ptr"`,
  or snapshot fallback on targets without pointer atomics), and bulk read
  helpers.
- `--no-default-features`: allocator-free `core` `no_std`, providing
  `traits::{Read, BufRead, Write, Seek, SeekFrom, Take}`, `ErrorKind`,
  `StaticIoError`, `IoError`, `Cursor`, `NullIo`, `Repeat`, `ReadCounter`,
  `WriteCounter`, `IoCounter`, `IoPair`, and `JoinIoError`.

## Reporting Security Issues

**Please do not report security vulnerabilities through public GitHub issues.**

If you believe you have found an issue meeting the
[definition of a security vulnerability][definition], please report it
privately as described below.

Instead, please report them to the repository maintainers by sending a **GPG
encrypted e-mail** to _all maintainers of a specific repo_ using their GPG keys.

A list of repository maintainers and their keys and e-mail addresses is
provided in [MAINTAINERS.md](./MAINTAINERS.md).

You should receive a response within 72 hours. If for some reason you do not,
please follow up via email to ensure we received your original message.

Please include the requested information listed below (as much as you can
provide) to help us better understand the nature and scope of the possible
issue:

* Type of issue (e.g. integer overflow/truncation, unexpected panic, resource exhaustion, or counter/split invariant violation)
* Full paths of source file(s) related to the manifestation of the issue
* The location of the affected source code (tag/branch/commit or direct URL)
* Rust toolchain, target architecture, and enabled features
* Affected type or trait (`CursorDeque`, `IoError`, `ReadCounter`, `WriteCounter`, `IoCounter`, `SplitIo`, etc.)
* Any other configuration required to reproduce the issue
* Step-by-step instructions to reproduce the issue
* Proof-of-concept or exploit code (if possible)
* Impact of the issue, including how an attacker might exploit the issue

This information will help us triage your report more quickly.

## Preferred Languages

We prefer all communications to be in English.

## Policy

We follow the principle of [Coordinated Vulnerability Disclosure][disclosure].

[definition]: https://aka.ms/opensource/security/definition
[disclosure]: https://aka.ms/opensource/security/cvd

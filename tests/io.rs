// SPDX-License-Identifier: Apache-2.0
//
// Written in 2019-2026 by Dr. Maxim Orlovsky <orlovsky@ubideco.org>

#[cfg(feature = "alloc")]
#[test]
fn deque_traits_work_across_vec_deque_variants() {
    use amplify_io::alloc::borrow::Cow;
    use amplify_io::alloc::boxed::Box;
    use amplify_io::alloc::collections::VecDeque;
    use amplify_io::{AsDequeMut, AsDequeRef};

    let mut owned = VecDeque::from([10u8, 20, 30]);
    assert_eq!(owned.as_deque_ref().front(), Some(&10));
    owned.as_deque_mut().push_front(5);

    let shared = &owned;
    assert_eq!(shared.as_deque_ref().len(), 4);

    let mut owned2 = owned.clone();
    let mut_ref = &mut owned2;
    assert_eq!(mut_ref.as_deque_ref().len(), 4);
    mut_ref.as_deque_mut().push_back(40);
    assert_eq!(owned2.len(), 5);

    let mut boxed = Box::new(owned2);
    assert_eq!(boxed.as_deque_ref().len(), 5);
    boxed.as_deque_mut().push_back(50);
    assert_eq!(boxed.as_deque_ref().len(), 6);

    let mut cow: Cow<'_, VecDeque<u8>> = Cow::Borrowed(&owned);
    assert_eq!(cow.as_deque_ref().len(), 4);
    cow.as_deque_mut().push_back(99);
    assert_eq!(cow.as_deque_ref().len(), 5);

    // `core::cell::Ref` and `RefMut` work under `no_std + alloc` without `std`.
    let cell = core::cell::RefCell::new(VecDeque::from([1u8, 2]));
    assert_eq!(cell.borrow().as_deque_ref().len(), 2);
    cell.borrow_mut().as_deque_mut().push_back(3);
    assert_eq!(cell.borrow().as_deque_ref().len(), 3);
}

#[cfg(feature = "std")]
mod std_tests {
    use std::collections::{HashSet, VecDeque};
    use std::error::Error as _;
    use std::io::{self, BufRead, IoSlice, IoSliceMut, Read, Seek, SeekFrom, Write};
    use std::net::{TcpListener, TcpStream};
    #[cfg(unix)]
    use std::os::unix::net::UnixStream;
    use std::thread;

    use amplify_io::{
        AsDequeRef, CursorDeque, IoCounter, IoError, IoPair, JoinIoError, NullIo, ReadCounter,
        SplitIo, SplitIoError, WriteCounter,
    };

    fn connected_tcp_pair() -> (TcpStream, TcpStream) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let client = TcpStream::connect(addr).unwrap();
        let (server, _) = listener.accept().unwrap();
        (client, server)
    }

    #[test]
    fn io_error_public_api_conversions_ordering_and_hashing() {
        let e_kind = IoError::from(io::ErrorKind::AddrInUse);
        assert_eq!(e_kind.kind(), io::ErrorKind::AddrInUse);
        assert!(e_kind.source().is_none());

        let e_custom_a = IoError::from(io::Error::new(io::ErrorKind::InvalidInput, "bad-a"));
        let e_custom_a2 = e_custom_a.clone();
        let e_custom_b = IoError::from(io::Error::new(io::ErrorKind::InvalidInput, "bad-b"));

        assert_eq!(e_custom_a, e_custom_a2);
        assert_ne!(e_custom_a, e_custom_b);
        assert_ne!(e_custom_a, e_kind);
        assert!(e_custom_a < e_custom_b);
        assert_eq!(
            e_custom_a.partial_cmp(&e_custom_a2),
            Some(core::cmp::Ordering::Equal)
        );
        assert_ne!(e_kind.cmp(&e_custom_a), core::cmp::Ordering::Equal);

        let mut set = HashSet::new();
        assert!(set.insert(e_custom_a2.clone()));
        assert!(!set.insert(e_custom_a2));

        assert!(format!("{e_custom_a}").contains("bad-a"));
        assert!(format!("{e_custom_a:?}").contains("bad-a"));

        let back_with_details: io::Error = e_custom_a.into();
        assert_eq!(back_with_details.to_string(), "bad-a");

        let back_from_kind: io::Error = e_kind.into();
        assert_eq!(back_from_kind.kind(), io::ErrorKind::AddrInUse);
        assert!(back_from_kind.get_ref().is_none());
    }

    #[test]
    fn counters_and_null_io_integration_with_pipes_tcp_and_cursor_deque() {
        let mut null = NullIo;
        assert_eq!(null.read(&mut [0u8; 4]).unwrap(), 0);
        assert_eq!(
            null.read_vectored(&mut [IoSliceMut::new(&mut [0u8; 2])])
                .unwrap(),
            0
        );
        assert_eq!(null.fill_buf().unwrap(), b"");
        null.consume(0);
        assert_eq!(null.write(b"abc").unwrap(), 3);
        assert_eq!(
            null.write_vectored(&[IoSlice::new(b"x"), IoSlice::new(b"yz")])
                .unwrap(),
            3
        );
        null.flush().unwrap();
        assert_eq!(null.seek(SeekFrom::Start(4)).unwrap(), 0);
        assert!(null.seek(SeekFrom::Current(-2)).is_err());
        let (nr, nw) = SplitIo::split(null).unwrap();
        assert_eq!(NullIo::join(nr, nw), NullIo);

        let mut rep = ReadCounter::repeat(0xAB);
        let mut four = [0u8; 4];
        rep.read_exact(&mut four).unwrap();
        assert_eq!(four, [0xAB; 4]);
        assert_eq!(rep.count(), 4);
        assert_eq!(rep.reset(), 4);
        assert!(rep.is_empty());

        let mut z = ReadCounter::zeros();
        z.read_exact(&mut four).unwrap();
        assert_eq!(four, [0; 4]);
        let (z_count, _) = z.into_parts();
        assert_eq!(z_count, 4);

        let mut sink = WriteCounter::new();
        sink.write_all(b"sizing").unwrap();
        assert_eq!(sink.count(), 6);
        assert_eq!(sink.reset(), 6);

        let mut deque_cursor: CursorDeque<VecDeque<u8>> = CursorDeque::default();
        assert!(deque_cursor.is_empty());
        deque_cursor.get_mut().extend(*b"line-a\nline-b");
        assert!(!deque_cursor.is_empty());
        assert!(!format!("{deque_cursor:?}").is_empty());
        assert_eq!(deque_cursor.clone(), deque_cursor);
        deque_cursor.seek(SeekFrom::Start(0)).unwrap();
        assert_eq!(
            deque_cursor.seek(SeekFrom::Current(-1)).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
        let mut counted_deque = ReadCounter::with(deque_cursor);
        let mut first_line = String::new();
        counted_deque.read_line(&mut first_line).unwrap();
        assert_eq!(first_line, "line-a\n");
        assert_eq!(counted_deque.count(), 7);
        let mut deque_cursor = counted_deque.into_reader();
        deque_cursor.seek(SeekFrom::End(0)).unwrap();
        assert_eq!(deque_cursor.fill_buf().unwrap(), b"");
        deque_cursor.write_all(b"!").unwrap();
        deque_cursor.flush().unwrap();
        deque_cursor.set_position(u64::MAX);
        assert_eq!(
            deque_cursor.write(b"x").unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
        assert_eq!(deque_cursor.into_inner().len(), 14);

        let rc_cell = std::cell::RefCell::new(VecDeque::from([1u8, 2]));
        assert_eq!(AsDequeRef::as_deque_ref(&rc_cell.borrow_mut()).len(), 2);
        let rw_cell = std::sync::RwLock::new(VecDeque::from([1u8, 2, 3]));
        assert_eq!(
            AsDequeRef::as_deque_ref(&rw_cell.write().unwrap()).len(),
            3
        );

        let (client, mut server) = connected_tcp_pair();
        let server_worker = thread::spawn(move || {
            let mut incoming = [0u8; 6];
            server.read_exact(&mut incoming).unwrap();
            assert_eq!(&incoming, b"abcdef");
            server.write_all(b"12345").unwrap();
            server
        });

        let mut tcp_counter = IoCounter::with(client);
        let (cr, mut cw) = tcp_counter.split().unwrap();
        cw.write_all(b"abc").unwrap();
        tcp_counter = IoCounter::<TcpStream>::join(cr, cw);
        {
            let (mut br, mut bw) = tcp_counter.as_stream().split().unwrap();
            bw.write_all(b"def").unwrap();
            let mut head = [0u8; 2];
            br.read_exact(&mut head).unwrap();
            assert_eq!(&head, b"12");
            let _ = <&TcpStream>::join(br, bw);
        }
        let mut rest = [0u8; 3];
        tcp_counter.read_exact(&mut rest).unwrap();
        assert_eq!(&rest, b"345");
        assert_eq!(tcp_counter.counts(), (3, 3));
        let (rc_val, wc_val, _raw_tcp) = tcp_counter.into_parts();
        assert_eq!((rc_val, wc_val), (3, 3));
        let _ = server_worker.join().unwrap();

        #[cfg(unix)]
        {
            let (u_client, mut u_server) = UnixStream::pair().unwrap();
            let (mut ur, mut uw) = u_client.split().unwrap();
            uw.write_all(b"ux").unwrap();
            let mut two = [0u8; 2];
            u_server.read_exact(&mut two).unwrap();
            assert_eq!(&two, b"ux");
            u_server.write_all(b"ok").unwrap();
            ur.read_exact(&mut two).unwrap();
            assert_eq!(&two, b"ok");
            let u_rejoined = UnixStream::join(ur, uw);
            let (mut ur_ref, mut uw_ref) = (&u_rejoined).split().unwrap();
            uw_ref.write_all(b"!!").unwrap();
            u_server.read_exact(&mut two).unwrap();
            assert_eq!(&two, b"!!");
            u_server.write_all(b"??").unwrap();
            ur_ref.read_exact(&mut two).unwrap();
            assert_eq!(&two, b"??");
            let _ = <&UnixStream>::join(ur_ref, uw_ref);
        }

        let _ = IoPair::stdio();
        let def_pair: IoPair<Vec<u8>, Vec<u8>> = IoPair::default();
        let cloned_pair = def_pair.clone();
        assert_eq!(def_pair, cloned_pair);
        assert_eq!(def_pair.cmp(&cloned_pair), core::cmp::Ordering::Equal);
        assert!(!format!("{def_pair:?}").is_empty());
        let mut pair_set = HashSet::new();
        assert!(pair_set.insert(def_pair));

        let s_err: SplitIoError<u8> = SplitIoError {
            original: 1,
            error: io::Error::from(io::ErrorKind::Other),
        };
        assert!(!format!("{s_err:?}").is_empty());
        let j_err = JoinIoError {
            reader: vec![1u8],
            writer: vec![2u8],
        };
        let j_err2 = j_err.clone();
        assert_eq!(j_err, j_err2);
        assert!(!format!("{j_err:?}").is_empty());
        let mut j_set = HashSet::new();
        assert!(j_set.insert(j_err.clone()));
        assert!(j_err.to_string().contains("different streams"));
        let _: io::Error = j_err.into();
    }
}

use bk2_stream::Movie;
use std::io::{Cursor, ErrorKind};
use std::time::Duration;

fn word(bytes: &mut [u8], at: usize, n: u32) {
    bytes[at..at + 4].copy_from_slice(&n.to_le_bytes());
}

// A single Bink Audio 1 mono DC block at 48 kHz, with all AC coefficients zero.
// Only 1800 of the 1920 available samples are requested by the packet.
fn mono(dc: u32) -> Vec<u8> {
    let mut payload = vec![0; 44];
    word(&mut payload, 0, 3600);
    word(&mut payload, 4, (dc << 7) | (23 << 2));
    // 2 reserved bits, two float29 coefficients, 25 eight-bit quantizers.
    for bit in (260..296).step_by(9) {
        for j in bit..bit + 5 {
            payload[4 + j / 8] |= 1 << (j % 8);
        }
    }
    payload
}

// Two one-macroblock slices, two GOPs. The first GOP supplies audio overlap
// to the second across an empty packet. All pictures and samples are synthetic.
fn fixture() -> Vec<u8> {
    let mut buf = vec![0; 80];
    buf[..4].copy_from_slice(b"KB2j");
    for (offset, n) in [
        (8, 4),
        (12, 58),
        (20, 32),
        (24, 64),
        (28, 30000),
        (32, 1001),
        (36, 0x10_0000),
        (40, 1),
        (48, 3840),
        (52, 48000 | (0x5000 << 16)),
    ] {
        word(&mut buf, offset, n);
    }
    for i in 0..4 {
        let key = i % 2 == 0;
        let offset = buf.len() as u32;
        word(&mut buf, 60 + i * 4, offset | u32::from(key));
        let audio = match i {
            0 => mono(4545),
            2 => mono(0),
            _ => vec![],
        };
        buf.extend((audio.len() as u32).to_le_bytes());
        buf.extend(audio);
        let flags: u32 = match i {
            0 => 0xff08_0000,
            2 => 0x5a08_0000,
            _ => 0,
        };
        buf.extend(flags.to_le_bytes());
        buf.extend(9u32.to_le_bytes());
        buf.extend([if key { 0x53 } else { 0 }; 2]);
    }
    let end = buf.len() as u32;
    word(&mut buf, 76, end);
    word(&mut buf, 4, end - 8);
    buf
}

#[test]
fn streams_and_rewinds() {
    let mut m = Movie::new(Cursor::new(fixture())).unwrap();
    let f = m.next_frame().unwrap().unwrap();
    assert_eq!(f.index, 0);
    assert_eq!(f.pts, Duration::ZERO);
    assert!(f.video.keyframe);
    assert_eq!(f.pcm.len(), 1800);
    assert!(f.pcm.iter().all(|&x| x != 0));
    let mut rgba = vec![0; 10_000];
    f.write_rgba(&mut rgba);
    assert_eq!(rgba.len(), 32 * 64 * 4);
    assert!(rgba.chunks_exact(4).all(|p| p == [127, 129, 127, 255]));
    let p = m.next_frame().unwrap().unwrap();
    assert_eq!(p.pts, Duration::from_nanos(33_366_666));
    assert!(p.pcm.is_empty());
    assert_eq!(p.video.alpha, f.video.alpha);
    let next = m.next_frame().unwrap().unwrap();
    assert!(next.pcm[..128].iter().any(|&v| v != 0));
    assert!(next.pcm[128..].iter().all(|&v| v == 0));
    let p = m.next_frame().unwrap().unwrap();
    assert_eq!(p.pts, Duration::from_micros(100100));
    p.write_rgba(&mut rgba);
    assert!(rgba.chunks_exact(4).all(|p| p[3] == 90));
    assert!(m.next_frame().unwrap().is_none());
    assert!(m.next_frame().unwrap().is_none());
    m.rewind();
    assert_eq!(m.position(), 0);
    let first = m.next_frame().unwrap().unwrap();
    assert_eq!(first.pcm, f.pcm);
    assert_eq!(first.video, f.video);
}

#[test]
fn seek_rebuilds_alpha_and_dct_overlap() {
    let mut m = Movie::new(Cursor::new(fixture())).unwrap();
    let sequential: Vec<_> = (0..4).map(|_| m.next_frame().unwrap().unwrap()).collect();
    for i in [3, 0, 2, 1, 2] {
        m.seek_frame(i).unwrap();
        assert_eq!(m.position(), i);
        let f = m.next_frame().unwrap().unwrap();
        assert_eq!(f.video, sequential[i].video);
        assert_eq!(f.pcm, sequential[i].pcm);
        assert_eq!(f.pts, sequential[i].pts);
    }
    assert_eq!(m.seek_frame(4).unwrap_err().kind(), ErrorKind::InvalidInput);
    assert_eq!(m.position(), 3);
}

#[test]
fn malformed_headers_are_rejected() {
    for (offset, value) in [
        (0, 0),
        (4, 123),
        (8, 0),
        (8, u32::MAX),
        (12, 10),
        (28, 0),
        (40, 2),
        (60, 80),
        (60, 79),
        (64, 78),
        (76, 100),
    ] {
        let mut bytes = fixture();
        word(&mut bytes, offset, value);
        assert!(Movie::new(Cursor::new(bytes)).is_err(), "field {offset}");
    }
    assert!(Movie::new(Cursor::new([0u8; 47])).is_err());
}

#[test]
fn silent_picture_replicates_chroma_at_odd_edges() {
    let mut bytes = vec![0; 56];
    bytes[..4].copy_from_slice(b"KB2j");
    for (at, value) in [
        (4, 58),
        (8, 1),
        (12, 10),
        (20, 31),
        (24, 63),
        (28, 30),
        (32, 1),
        (48, 57),
        (52, 66),
    ] {
        word(&mut bytes, at, value);
    }
    bytes.extend([0, 0, 0, 0, 9, 0, 0, 0, 0x53, 0x53]);
    let mut m = Movie::new(Cursor::new(bytes)).unwrap();
    let frame = m.next_frame().unwrap().unwrap();
    assert!(frame.video.alpha.is_none());
    assert!(frame.pcm.is_empty());
    let mut rgba = Vec::new();
    frame.write_rgba(&mut rgba);
    assert_eq!(rgba.len(), 31 * 63 * 4);
    assert!(rgba.chunks_exact(4).all(|p| p == [127, 129, 127, 255]));
}

#[test]
fn invalid_pcm_length_requires_reset() {
    let mut bytes = fixture();
    word(&mut bytes, 84, 3900); // exceeds one mono block
    let mut m = Movie::new(Cursor::new(bytes)).unwrap();
    assert!(m.next_frame().unwrap_err().to_string().contains("PCM"));
    assert!(m.next_frame().unwrap_err().to_string().contains("rewind"));
    m.rewind();
    assert!(m.next_frame().unwrap_err().to_string().contains("PCM"));
}

#[test]
fn damaged_video_does_not_poison_later_keyframes() {
    let mut bytes = fixture();
    word(&mut bytes, 132, u32::MAX); // offset of second slice in first picture
    let mut m = Movie::new(Cursor::new(bytes)).unwrap();
    assert!(m.next_frame().is_err());
    m.seek_frame(2).unwrap();
    assert_eq!(m.next_frame().unwrap().unwrap().index, 2);
}

#[test]
#[ignore = "set BK2_SAMPLE to a local KB2j movie"]
fn local_seek_matches_sequential() {
    let mut movie = Movie::open(std::env::var_os("BK2_SAMPLE").expect("BK2_SAMPLE")).unwrap();
    let len = movie.header().frames.len();
    let key = movie
        .header()
        .frames
        .iter()
        .enumerate()
        .skip(1)
        .find(|(_, f)| f.keyframe)
        .map_or(0, |(i, _)| i);
    let last = (key + 2).min(len - 1);
    let mut expected = Vec::new();
    for i in 0..=last {
        let frame = movie.next_frame().unwrap().unwrap();
        if i >= key {
            expected.push(frame);
        }
    }
    for f in expected.iter().rev() {
        movie.seek_frame(f.index).unwrap();
        let other = movie.next_frame().unwrap().unwrap();
        assert_eq!(other.index, f.index);
        assert_eq!(other.pts, f.pts);
        assert!(other.pcm == f.pcm, "audio differs at frame {}", f.index);
        assert!(
            other.video == f.video,
            "picture differs at frame {}",
            f.index
        );
    }
}

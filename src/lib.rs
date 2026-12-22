//! Incremental decoding of indexed KB2j movies. No native libraries or external processes.
//!
//! ```no_run
//! use bk2_stream::Movie;
//! let mut movie = Movie::open("cutscene.bk2")?;
//! let mut rgba = Vec::new();
//! while let Some(frame) = movie.next_frame()? {
//!     frame.write_rgba(&mut rgba);
//!     // Feed frame.pcm to an audio queue and present rgba at frame.pts.
//! }
//! # Ok::<(), std::io::Error>(())
//! ```

mod color;
use bink2::container::{MAX_FRAMES, audio_decoded_size, split_frame};
use bink2::{AudioDecoder, Container, Decoder, DecoderOptions, FrameEntry};
pub use bink2::{AudioTrack, Header, VideoFrame};
use std::fs::File;
use std::io::{self, Error, ErrorKind, Read, Seek, SeekFrom};
use std::path::Path;
use std::time::Duration;

const FIXED: usize = 48;
const MAX_PACKET: u32 = 16 * 1024 * 1024;
const MAX_AUDIO: usize = 512 * 1024;

fn invalid(message: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> Error {
    Error::new(ErrorKind::InvalidData, message)
}

fn le32(data: &[u8], start: usize) -> u32 {
    u32::from_le_bytes(data[start..start + 4].try_into().unwrap())
}

fn read_index(reader: &mut (impl Read + Seek)) -> io::Result<Header> {
    let len = reader.seek(SeekFrom::End(0))?;
    reader.rewind()?;
    let mut fixed = [0; FIXED];
    reader.read_exact(&mut fixed)?;
    if &fixed[..4] != b"KB2j" {
        return Err(invalid("expected a standalone KB2j stream"));
    }
    if len != u64::from(le32(&fixed, 4)) + 8 || len > u32::MAX as u64 {
        return Err(invalid("inconsistent KB2j file size"));
    }
    let count = le32(&fixed, 8);
    let tracks = le32(&fixed, 40);
    if !(1..=MAX_FRAMES).contains(&count) || tracks > 1 {
        return Err(invalid(
            "expected 1..=1000000 frames and at most one audio track",
        ));
    }
    let end = FIXED + tracks as usize * 12 + (count as usize + 1) * 4;
    if end as u64 >= len {
        return Err(invalid("truncated KB2j index"));
    }
    let mut bytes = fixed.to_vec();
    bytes.resize(end, 0);
    reader.read_exact(&mut bytes[FIXED..])?;
    if le32(&bytes, end - 4) as u64 != len {
        return Err(invalid("invalid end offset"));
    }
    let h = Container::parse(&bytes).map_err(invalid)?.header;
    if !h.frames[0].keyframe || (h.frames[0].offset as usize) < end {
        return Err(invalid("invalid first keyframe"));
    }
    for f in &h.frames {
        if f.size == 0 || f.size > h.largest_frame || f.size > MAX_PACKET {
            return Err(invalid("empty or oversized frame packet"));
        }
    }
    Ok(h)
}

/// One display picture and the audio packet stored with it. Audio is interleaved
/// signed 16-bit PCM. Queue it continuously: a packet may lead its picture or be empty.
#[derive(Debug)]
pub struct Frame {
    pub index: usize,
    pub pts: Duration,
    pub video: VideoFrame,
    pub pcm: Vec<i16>,
}

/// A seekable decode session. Only the index, decoder state and a packet buffer
/// stay resident. The caller owns returned frames.
pub struct Movie<R> {
    reader: R,
    header: Header,
    video: Decoder,
    audio: Option<AudioDecoder>,
    buffer: Vec<u8>,
    next: usize,
    failed: bool,
}

impl Movie<File> {
    /// Opens a local KB2j file.
    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        Self::new(File::open(path)?)
    }
}

impl<R: Read + Seek> Movie<R> {
    /// Reads the header and frame table, without decoding picture or sound.
    pub fn new(mut reader: R) -> io::Result<Self> {
        let header = read_index(&mut reader)?;
        let mut video = Decoder::new(&header).map_err(invalid)?;
        video.set_options(DecoderOptions {
            threads: 1,
            ..Default::default()
        });
        let audio = header
            .audio_tracks
            .first()
            .map(|t| AudioDecoder::new(t, header.revision))
            .transpose()
            .map_err(invalid)?;
        Ok(Self {
            reader,
            header,
            video,
            audio,
            buffer: Vec::new(),
            next: 0,
            failed: false,
        })
    }

    pub fn header(&self) -> &Header {
        &self.header
    }

    /// Position of the next packet, or the frame count at EOF.
    pub fn position(&self) -> usize {
        self.next
    }

    /// Reset both prediction and audio overlap state, including after an error.
    pub fn rewind(&mut self) {
        self.video.reset();
        if let Some(a) = &mut self.audio {
            a.reset();
        }
        self.next = 0;
        self.failed = false;
    }

    /// Prepare a zero-based frame for the next call to [Self::next_frame].
    /// Reconstructs picture references from the nearest keyframe. The previous
    /// nonempty DCT packet supplies the overlap for the requested audio packet.
    /// This is packet seeking, not sample-accurate seeking to a wall-clock time.
    pub fn seek_frame(&mut self, index: usize) -> io::Result<()> {
        if index >= self.header.frames.len() {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                "frame index out of range",
            ));
        }
        let key = self.header.frames[..=index]
            .iter()
            .rposition(|f| f.keyframe)
            .expect("index starts with a keyframe");
        self.rewind();
        self.failed = true;
        self.next = key;
        if let Some(audio) = &mut self.audio {
            // Read only the audio prefix. No preceding picture data is needed here.
            for f in self.header.frames[..key].iter().rev() {
                self.reader.seek(SeekFrom::Start(f.offset.into()))?;
                if f.size < 4 {
                    return Err(invalid("missing audio packet size"));
                }
                let mut prefix = [0; 4];
                self.reader.read_exact(&mut prefix)?;
                let n = u32::from_le_bytes(prefix);
                if n == 0 {
                    continue;
                }
                if n > f.size - 4 || n as usize > MAX_AUDIO {
                    return Err(invalid("invalid audio packet size"));
                }
                self.buffer.resize(n as usize, 0);
                self.reader.read_exact(&mut self.buffer)?;
                if !decode_audio(audio, &self.buffer)?.is_empty() {
                    break;
                }
            }
        }
        self.failed = false;
        while self.next < index {
            self.next_frame()?;
        }
        Ok(())
    }

    /// Returns None at EOF. After a read or decode error, seek or rewind before retrying.
    pub fn next_frame(&mut self) -> io::Result<Option<Frame>> {
        if self.failed {
            return Err(invalid("decoder needs a seek or rewind after an error"));
        }
        let Some(entry) = self.header.frames.get(self.next) else {
            return Ok(None);
        };
        self.failed = true;
        read_packet(&mut self.reader, entry, &mut self.buffer)?;
        let packet = split_frame(&self.buffer, self.header.audio_tracks.len(), entry.keyframe)
            .map_err(invalid)?;
        let pcm = match &mut self.audio {
            Some(audio) => decode_audio(audio, packet.audio[0])?,
            None => Vec::new(),
        };
        let video = self
            .video
            .decode(packet.video, packet.keyframe)
            .map_err(invalid)?;
        if self.video.slice_reports().iter().any(|s| !s.in_sync()) {
            return Err(invalid("video slice did not end at its declared boundary"));
        }
        let pts = timestamp(self.next, self.header.fps_num, self.header.fps_den);
        let frame = Frame {
            index: self.next,
            pts,
            video,
            pcm,
        };
        self.next += 1;
        self.failed = false;
        Ok(Some(frame))
    }
}

fn timestamp(index: usize, num: u32, den: u32) -> Duration {
    let ticks = index as u64 * u64::from(den);
    let rate = u64::from(num);
    Duration::new(ticks / rate, ((ticks % rate) * 1_000_000_000 / rate) as u32)
}

fn read_packet(
    reader: &mut (impl Read + Seek),
    f: &FrameEntry,
    buf: &mut Vec<u8>,
) -> io::Result<()> {
    reader.seek(SeekFrom::Start(f.offset.into()))?;
    buf.resize(f.size as usize, 0);
    reader.read_exact(buf)
}

fn decode_audio(decoder: &mut AudioDecoder, payload: &[u8]) -> io::Result<Vec<i16>> {
    if payload.is_empty() {
        return Ok(Vec::new());
    }
    let n = audio_decoded_size(payload).ok_or_else(|| invalid("truncated audio header"))? as usize;
    if payload.len() > MAX_AUDIO
        || n > 4 * 1024 * 1024
        || !n.is_multiple_of(2 * decoder.channels() as usize)
    {
        return Err(invalid("invalid audio size or partial sample frame"));
    }
    let mut pcm = Vec::new();
    decoder.decode(payload, &mut pcm).map_err(invalid)?;
    // The final DCT transform still generates a full block. Its tail is padding.
    trim_pcm(
        &mut pcm,
        n / 2,
        decoder.block_samples() * decoder.channels() as usize,
    )?;
    Ok(pcm)
}

fn trim_pcm(pcm: &mut Vec<i16>, wanted: usize, block: usize) -> io::Result<()> {
    if pcm.len() < wanted || pcm.len() - wanted >= block {
        return Err(invalid("declared PCM length disagrees with decoded blocks"));
    }
    pcm.truncate(wanted);
    Ok(())
}

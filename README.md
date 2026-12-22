# bk2-rs

A Rust library and command-line decoder for streaming **KB2j** Bink 2 movies
from disk. It produces YUV 4:2:0, optional full-resolution alpha, RGBA8 and
interleaved PCM. The build is self-contained and runs without Wine, a Windows
DLL, FFmpeg or an external decoder process.

The codec core comes from [codingkoala/bink2-decoder](https://github.com/codingkoala/bink2-decoder).
This project adds a fix for constant-alpha pictures, a seekable reader,
audio padding removal, RGBA output and a CLI. See [credits](CREDITS.md) and
[codec changes](vendor/bink2/PATCHES.md).

## Try a local movie

Use a recent stable Rust toolchain with Cargo. You supply your own movies.

```sh
cargo build --release --locked --offline
./target/release/bk2 check movie.bk2
./target/release/bk2 rgba movie.bk2 9 1 > frame.rgba
./target/release/bk2 pcm movie.bk2 > audio.pcm
```

* `check FILE...` decodes every picture and audio packet, checks slice
  boundaries and reports totals. It exits unsuccessfully if any input fails.
* `rgba FILE [FIRST [COUNT]]` emits tightly packed, straight-alpha RGBA8
  frames. The example extracts the tenth picture. The default range is the
  entire movie, which can produce a large amount of data.
* `pcm FILE` emits signed little-endian 16-bit samples, interleaved by channel.
  The tool prints format information to standard error. Raw outputs have no
  file header.

## Use from Rust

```toml
[dependencies]
bk2-stream = { git = "https://github.com/ferivoq/bk2-rs" }
```

```rust
use bk2_stream::Movie;

fn main() -> std::io::Result<()> {
    let mut movie = Movie::open("movie.bk2")?;
    let mut rgba = Vec::new();
    while let Some(frame) = movie.next_frame()? {
        frame.write_rgba(&mut rgba);
        println!("Frame {} at {:?}, {} samples", frame.index, frame.pts, frame.pcm.len());
    }
    Ok(())
}
```

`Movie::new` accepts a `Read + Seek` source. The reader retains the frame
index, codec state and a reusable compressed packet buffer. It decodes on
the calling thread. For a GPU renderer, upload the planes in `frame.video`
directly to avoid CPU color conversion. Present pictures at `frame.pts` and
queue `frame.pcm` continuously. Audio can arrive early, and some pictures
have no samples. Read the channel and sample rate metadata from
`movie.header().audio_tracks`.

`seek_frame(i)` prepares zero-based frame `i` by reconstructing references
from the nearest keyframe and restoring DCT overlap. This reproduces packet
contents. A playback engine still needs to align its audio queue to the
desired sample position. Use `rewind()` for a new pass. Seek or rewind after
a decode error.

## Scope and testing

The streaming API accepts standalone indexed KB2j files with a terminal
offset and either no audio or one mono/stereo DCT track. It rejects other
revisions, RDFT audio and multiple tracks. It limits the index to one million
frames, each packet to 16 MiB and compressed audio per packet to 512 KiB.
Use trusted local files. This is an experimental decoder.

```sh
cargo test --locked --offline
cargo test --release --offline --manifest-path vendor/bink2/Cargo.toml
BK2_SAMPLE=movie.bk2 cargo test --release --test stream -- --ignored
```

Default tests generate synthetic pictures and audio in memory. The optional
test compares seeking near a keyframe to linear decoding of a local movie.

### Steam edition of STEINS;GATE

The initial Linux test ran `bk2 check` to EOF on both sets of installed
movies. All files used revision KB2j. Each set contained 33 movies with
stereo audio and four silent movies with alpha.

| Resolution | Files decoded | Video frames | Audio sample frames |
| --- | ---: | ---: | ---: |
| 1280 × 720 | 37 / 37 | 51,530 | 82,810,708 |
| 1920 × 1080 | 37 / 37 | 52,199 | 82,786,595 |

Packet seeks matched linear decoding on eight files. A separate spot check
compared the RGBA output with six 720p effect frames and one 1080p cutscene
frame from the original decoder. Alpha matched exactly in those samples.
The maximum absolute RGB difference was one level per 8-bit channel.

The full-file check verifies decoding and slice alignment. The spot check
covers only those seven pictures. Full visual equivalence, audio sample
accuracy and in-engine playback timing remain unverified.

## License

[Apache-2.0](LICENSE). See [CREDITS.md](CREDITS.md) for attribution. No game
assets, reference captures or vendor binaries are distributed here.

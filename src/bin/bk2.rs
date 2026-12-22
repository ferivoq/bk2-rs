use bk2_stream::Movie;
use std::env;
use std::error::Error;
use std::io::{self, Write};
use std::path::Path;
use std::time::Instant;

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const USAGE: &str = "bk2 check FILE...\nbk2 rgba FILE [FIRST [COUNT]]\nbk2 pcm FILE\n\nRaw output goes to stdout. Frame numbers start at zero.";

fn check(path: &Path) -> Result<(usize, u64)> {
    let mut movie = Movie::open(path)?;
    let start = Instant::now();
    let mut samples = 0u64;
    let channels = movie
        .header()
        .audio_tracks
        .first()
        .map_or(1, |a| if a.is_stereo() { 2 } else { 1 });
    while let Some(frame) = movie
        .next_frame()
        .map_err(|e| format!("frame {}: {e}", movie.position()))?
    {
        samples += frame.pcm.len() as u64 / channels;
    }
    let h = movie.header();
    println!(
        "{}: {}x{} {}/{} fps, {} frames, {} audio sample frames, {:.3}s",
        path.display(),
        h.width,
        h.height,
        h.fps_num,
        h.fps_den,
        movie.position(),
        samples,
        start.elapsed().as_secs_f64()
    );
    Ok((movie.position(), samples))
}

fn extract(path: &Path, rgba: bool, first: usize, count: Option<usize>) -> Result<()> {
    let mut movie = Movie::open(path)?;
    let h = movie.header();
    let len = h.frames.len();
    if first >= len || count.is_some_and(|n| n > len - first) {
        return Err("invalid frame range".into());
    }
    if rgba {
        eprintln!(
            "RGBA8 {}x{}, {}/{} fps",
            h.width, h.height, h.fps_num, h.fps_den
        );
    } else {
        let t = h.audio_tracks.first().ok_or("no audio track")?;
        eprintln!(
            "s16le {} Hz, {} channel(s)",
            t.sample_rate,
            if t.is_stereo() { 2 } else { 1 }
        );
    }
    movie.seek_frame(first)?;
    let mut out = io::BufWriter::new(io::stdout().lock());
    let mut bytes = Vec::new();
    for _ in 0..count.unwrap_or(len - first) {
        let frame = movie.next_frame()?.ok_or("unexpected end of file")?;
        if rgba {
            frame.write_rgba(&mut bytes);
        } else {
            bytes.clear();
            bytes.extend(frame.pcm.iter().flat_map(|x| x.to_le_bytes()));
        }
        out.write_all(&bytes)?;
    }
    out.flush()?;
    Ok(())
}

fn run() -> Result<()> {
    let mut args = env::args_os().skip(1);
    let command = args.next().ok_or(USAGE)?;
    let files: Vec<_> = args.collect();
    match command.to_str() {
        Some("--help" | "-h") => println!("{USAGE}"),
        Some("check") if !files.is_empty() => {
            let (mut frames, mut samples, mut bad) = (0, 0, 0);
            for f in &files {
                let path = Path::new(f);
                match check(path) {
                    Ok((n, s)) => {
                        frames += n;
                        samples += s;
                    }
                    Err(e) => {
                        eprintln!("{}: {e}", path.display());
                        bad += 1;
                    }
                }
            }
            println!(
                "{} of {} passed, {frames} frames, {samples} audio sample frames",
                files.len() - bad,
                files.len()
            );
            if bad != 0 {
                return Err("decode check failed".into());
            }
        }
        Some("rgba") if (1..=3).contains(&files.len()) => {
            let arg = |i: usize| {
                files
                    .get(i)
                    .map(|a| a.to_string_lossy().parse::<usize>())
                    .transpose()
            };
            extract(Path::new(&files[0]), true, arg(1)?.unwrap_or(0), arg(2)?)?;
        }
        Some("pcm") if files.len() == 1 => extract(Path::new(&files[0]), false, 0, None)?,
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

fn main() -> std::process::ExitCode {
    if let Err(e) = run() {
        if e.downcast_ref::<io::Error>()
            .is_some_and(|e| e.kind() == io::ErrorKind::BrokenPipe)
        {
            return std::process::ExitCode::SUCCESS;
        }
        eprintln!("{e}");
        return std::process::ExitCode::FAILURE;
    }
    std::process::ExitCode::SUCCESS
}

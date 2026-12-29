//! Animated GIFs. Each frame is composed into the whole canvas it shows, and
//! a timeline says which frame is up at a given moment after the animation
//! started. Frames are kept only up to a byte cap: past it, the GIF shows its
//! first frame, as a still.

use std::sync::Arc;
use std::time::{Duration, Instant};

use super::decode::fits_texture;
use super::load::Loaded;
use super::mips;

/// Frame bytes kept per animation. Past this the GIF shows its first frame.
const BYTES_CAP: usize = 128 * 1024 * 1024;

/// A frame that asks for less than 20 ms shows for 100 ms, as browsers and
/// iOS do: encoders write 0 or 1 to mean "as fast as you can".
const SHORTEST_DELAY: Duration = Duration::from_millis(20);
const SLOW_DELAY: Duration = Duration::from_millis(100);

/// An animated image: each frame's pixels (mip levels included), and when
/// each starts within one play through.
pub(super) struct Animation {
    width: u32,
    height: u32,
    frames: Vec<Arc<[u8]>>,
    /// When each frame starts, counted from the start of a play.
    starts: Vec<Duration>,
    /// How long one play through takes.
    play: Duration,
    /// How many play throughs; None to loop forever.
    plays: Option<u32>,
}

impl Animation {
    fn new(width: u32, height: u32, timed: Vec<(Arc<[u8]>, Duration)>, plays: Option<u32>) -> Self {
        let mut starts = Vec::with_capacity(timed.len());
        let mut play = Duration::ZERO;
        for (_, delay) in &timed {
            starts.push(play);
            play += *delay;
        }
        let frames = timed.into_iter().map(|(pixels, _)| pixels).collect();
        Self {
            width,
            height,
            frames,
            starts,
            play,
            plays,
        }
    }

    /// The frame up `elapsed` after the start, and how long until the next
    /// one replaces it (None once it holds on the last frame).
    fn frame_at(&self, elapsed: Duration) -> (usize, Option<Duration>) {
        let last = self.frames.len().saturating_sub(1);
        let play_nanos = self.play.as_nanos();
        if self
            .plays
            .is_some_and(|plays| elapsed.as_nanos() >= play_nanos * u128::from(plays))
        {
            return (last, None);
        }
        // Every frame lasts at least 20 ms, so a play is never empty. The
        // frame count is capped, so a play fits in u64 nanoseconds.
        let into_play = Duration::from_nanos((elapsed.as_nanos() % play_nanos) as u64);
        let index = self
            .starts
            .partition_point(|start| *start <= into_play)
            .saturating_sub(1);
        let end = self.starts.get(index + 1).copied().unwrap_or(self.play);
        (index, Some(end.saturating_sub(into_play)))
    }
}

/// An animation on screen: when it started, and which frame was uploaded last.
pub(super) struct Playback {
    animation: Animation,
    started: Instant,
    /// The index of the frame last uploaded.
    pub(super) shown: usize,
}

impl Playback {
    pub(super) fn new(animation: Animation, started: Instant) -> Self {
        Self {
            animation,
            started,
            shown: 0,
        }
    }

    pub(super) fn size(&self) -> (u32, u32) {
        (self.animation.width, self.animation.height)
    }

    pub(super) fn pixels(&self, index: usize) -> Arc<[u8]> {
        self.animation.frames[index].clone()
    }

    /// The frame up at `now`, and the instant the next one is due (None
    /// once the animation holds on its last frame).
    pub(super) fn frame_at(&self, now: Instant) -> (usize, Option<Instant>) {
        let elapsed = now.saturating_duration_since(self.started);
        let (index, until) = self.animation.frame_at(elapsed);
        (index, until.and_then(|until| now.checked_add(until)))
    }
}

/// Decodes a GIF: an animation if it has more than one frame, else a still.
pub(super) fn decode(bytes: &[u8], max_dim: u32) -> Result<Loaded, String> {
    decode_capped(bytes, max_dim, BYTES_CAP)
}

fn decode_capped(bytes: &[u8], max_dim: u32, cap: usize) -> Result<Loaded, String> {
    let mut options = gif::DecodeOptions::new();
    options.set_color_output(gif::ColorOutput::RGBA);
    let mut decoder = options.read_info(bytes).map_err(|e| e.to_string())?;
    let size = (u32::from(decoder.width()), u32::from(decoder.height()));
    fits_texture(size.0, size.1, max_dim)?;
    let plays = plays(decoder.repeat());
    let mut frames = composed_frames(&mut decoder, size, cap)?;
    if frames.len() == 1 {
        let (rgba, _) = frames.remove(0);
        return Ok(Loaded::still(rgba, size.0, size.1));
    }
    let timed: Vec<(Arc<[u8]>, Duration)> = frames
        .into_iter()
        .map(|(rgba, delay)| (Arc::from(mips::chain(rgba, size.0, size.1)), delay))
        .collect();
    Ok(Loaded::Animated(Animation::new(
        size.0, size.1, timed, plays,
    )))
}

/// How many play throughs a loop count gives; None to loop forever. A file
/// without the loop extension reads as 0, which also loops forever, as iOS
/// plays it.
fn plays(repeat: gif::Repeat) -> Option<u32> {
    match repeat {
        gif::Repeat::Infinite | gif::Repeat::Finite(0) => None,
        gif::Repeat::Finite(loops) => Some(u32::from(loops) + 1),
    }
}

/// The time a GIF delay (in hundredths of a second) stays on screen.
fn frame_delay(centiseconds: u16) -> Duration {
    let delay = Duration::from_millis(u64::from(centiseconds) * 10);
    if delay < SHORTEST_DELAY {
        SLOW_DELAY
    } else {
        delay
    }
}

/// Each frame as the whole canvas it shows, with its delay. Past the cap,
/// only the first frame is kept.
fn composed_frames(
    decoder: &mut gif::Decoder<&[u8]>,
    (width, height): (u32, u32),
    cap: usize,
) -> Result<Vec<(Vec<u8>, Duration)>, String> {
    let canvas_bytes = width as usize * height as usize * 4;
    let mut canvas = vec![0u8; canvas_bytes];
    let mut frames: Vec<(Vec<u8>, Duration)> = Vec::new();
    while let Some(frame) = decoder.read_next_frame().map_err(|e| e.to_string())? {
        if !frames.is_empty() && (frames.len() + 1) * canvas_bytes > cap {
            log::warn!(
                "animation of {width}x{height} is over {cap} bytes; showing its first frame"
            );
            frames.truncate(1);
            break;
        }
        // Previous disposal puts the canvas back as it was before this frame.
        let before = matches!(frame.dispose, gif::DisposalMethod::Previous).then(|| canvas.clone());
        draw(&mut canvas, (width, height), frame);
        frames.push((canvas.clone(), frame_delay(frame.delay)));
        match (frame.dispose, before) {
            (gif::DisposalMethod::Background, _) => clear(&mut canvas, (width, height), frame),
            (_, Some(before)) => canvas = before,
            _ => {}
        }
    }
    if frames.is_empty() {
        return Err("the gif has no frame".into());
    }
    Ok(frames)
}

/// The canvas pixel and the frame pixel for each pixel of the frame that
/// lies on the canvas.
fn covered(
    frame: &gif::Frame,
    (width, height): (u32, u32),
) -> impl Iterator<Item = (usize, usize)> {
    let (width, height) = (width as usize, height as usize);
    let (left, top) = (usize::from(frame.left), usize::from(frame.top));
    let (frame_w, frame_h) = (usize::from(frame.width), usize::from(frame.height));
    (0..frame_h)
        .flat_map(move |y| (0..frame_w).map(move |x| (y, x)))
        .filter(move |&(y, x)| left + x < width && top + y < height)
        .map(move |(y, x)| ((top + y) * width + left + x, y * frame_w + x))
}

/// Draws the frame over the canvas. A transparent pixel leaves what is under
/// it.
fn draw(canvas: &mut [u8], size: (u32, u32), frame: &gif::Frame) {
    for (at, from) in covered(frame, size) {
        let Some(pixel) = frame.buffer.get(from * 4..from * 4 + 4) else {
            continue;
        };
        if pixel[3] != 0 {
            canvas[at * 4..at * 4 + 4].copy_from_slice(pixel);
        }
    }
}

/// Clears the frame's area of the canvas to transparent.
fn clear(canvas: &mut [u8], size: (u32, u32), frame: &gif::Frame) {
    for (at, _) in covered(frame, size) {
        canvas[at * 4..at * 4 + 4].fill(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gif::DisposalMethod::{Background, Keep, Previous};

    /// Black, red and green. Index 0 (black) is transparent in these GIFs.
    const PALETTE: [u8; 9] = [0, 0, 0, 200, 100, 50, 30, 220, 90];
    const RED: [u8; 4] = [200, 100, 50, 255];
    const GREEN: [u8; 4] = [30, 220, 90, 255];
    const CLEAR: [u8; 4] = [0, 0, 0, 0];

    fn frame(
        left: u16,
        top: u16,
        width: u16,
        height: u16,
        index: u8,
        dispose: gif::DisposalMethod,
    ) -> gif::Frame<'static> {
        gif::Frame {
            left,
            top,
            width,
            height,
            buffer: vec![index; usize::from(width) * usize::from(height)].into(),
            delay: 5,
            dispose,
            transparent: Some(0),
            ..Default::default()
        }
    }

    /// A 2x2 GIF of these frames, with an optional loop count.
    fn gif_bytes(frames: &[gif::Frame], repeat: Option<gif::Repeat>) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut encoder = gif::Encoder::new(&mut bytes, 2, 2, &PALETTE).expect("gif header");
        if let Some(repeat) = repeat {
            encoder.set_repeat(repeat).expect("loop count");
        }
        for frame in frames {
            encoder.write_frame(frame).expect("gif frame");
        }
        drop(encoder);
        bytes
    }

    fn animated(bytes: &[u8]) -> Animation {
        match decode(bytes, 8192) {
            Ok(Loaded::Animated(animation)) => animation,
            _ => panic!("expected an animation"),
        }
    }

    /// The pixels of frame `index` at full size, one RGBA pixel per entry.
    fn pixels(animation: &Animation, index: usize) -> Vec<[u8; 4]> {
        animation.frames[index][..16]
            .chunks_exact(4)
            .map(|p| [p[0], p[1], p[2], p[3]])
            .collect()
    }

    #[test]
    fn a_transparent_pixel_leaves_the_frame_under_it() {
        let bytes = gif_bytes(
            &[frame(0, 0, 2, 2, 1, Keep), frame(0, 0, 1, 1, 0, Keep)],
            None,
        );
        assert_eq!(pixels(&animated(&bytes), 1), [RED; 4]);
    }

    #[test]
    fn background_disposal_clears_the_frame_before_the_next_one() {
        let bytes = gif_bytes(
            &[frame(0, 0, 2, 2, 1, Background), frame(1, 1, 1, 1, 2, Keep)],
            None,
        );
        assert_eq!(pixels(&animated(&bytes), 1), [CLEAR, CLEAR, CLEAR, GREEN]);
    }

    #[test]
    fn previous_disposal_restores_the_canvas_from_before_the_frame() {
        let bytes = gif_bytes(
            &[
                frame(0, 0, 2, 2, 1, Keep),
                frame(0, 0, 1, 1, 2, Previous),
                frame(1, 0, 1, 1, 2, Keep),
            ],
            None,
        );
        let animation = animated(&bytes);
        assert_eq!(pixels(&animation, 1)[0], GREEN);
        // The green dot went with its frame: the third starts from the red.
        assert_eq!(pixels(&animation, 2), [RED, GREEN, RED, RED]);
    }

    #[test]
    fn loop_counts_map_to_plays() {
        let two = [frame(0, 0, 2, 2, 1, Keep), frame(0, 0, 1, 1, 2, Keep)];
        let plays_for = |repeat| animated(&gif_bytes(&two, repeat)).plays;
        assert_eq!(plays_for(Some(gif::Repeat::Finite(2))), Some(3));
        assert_eq!(plays_for(Some(gif::Repeat::Infinite)), None);
        assert_eq!(plays_for(None), None);
    }

    #[test]
    fn a_single_frame_gif_is_a_still() {
        let bytes = gif_bytes(&[frame(0, 0, 2, 2, 1, Keep)], None);
        match decode(&bytes, 8192) {
            Ok(Loaded::Still(still)) => {
                assert_eq!(
                    (still.size, &still.rgba[..16]),
                    ((2, 2), &RED.repeat(4)[..])
                );
            }
            _ => panic!("expected a still"),
        }
    }

    #[test]
    fn past_the_cap_only_the_first_frame_is_kept() {
        let bytes = gif_bytes(
            &[frame(0, 0, 2, 2, 1, Keep), frame(0, 0, 1, 1, 2, Keep)],
            None,
        );
        // Two canvases of 16 bytes: a cap of 31 holds one, 32 holds both.
        assert!(matches!(
            decode_capped(&bytes, 8192, 31),
            Ok(Loaded::Still(_))
        ));
        assert!(matches!(
            decode_capped(&bytes, 8192, 32),
            Ok(Loaded::Animated(_))
        ));
    }

    #[test]
    fn delays_under_twenty_milliseconds_count_as_a_hundred() {
        assert_eq!(frame_delay(0), SLOW_DELAY);
        assert_eq!(frame_delay(1), SLOW_DELAY);
        assert_eq!(frame_delay(2), Duration::from_millis(20));
        assert_eq!(frame_delay(5), Duration::from_millis(50));
    }

    fn timed(delay: Duration) -> (Arc<[u8]>, Duration) {
        (Arc::from(vec![0u8; 4]), delay)
    }

    #[test]
    fn the_timeline_moves_through_frames_and_holds_after_its_plays() {
        let ms = Duration::from_millis;
        let animation = Animation::new(1, 1, vec![timed(ms(100)), timed(ms(200))], Some(2));
        assert_eq!(animation.frame_at(ms(0)), (0, Some(ms(100))));
        assert_eq!(animation.frame_at(ms(150)), (1, Some(ms(150))));
        assert_eq!(animation.frame_at(ms(300)), (0, Some(ms(100))));
        assert_eq!(animation.frame_at(ms(599)), (1, Some(ms(1))));
        assert_eq!(animation.frame_at(ms(600)), (1, None));
    }

    #[test]
    fn playback_schedules_the_next_frame_at_an_instant() {
        let ms = Duration::from_millis;
        let started = Instant::now();
        let animation = Animation::new(1, 1, vec![timed(ms(100)), timed(ms(100))], None);
        let (index, due) = Playback::new(animation, started).frame_at(started + ms(120));
        assert_eq!((index, due), (1, Some(started + ms(200))));
    }
}

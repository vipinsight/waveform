//! Takes the far end back out of the microphone track.
//!
//! On speakers, the mic hears the meeting too: a delayed, roomy copy of
//! everything in `system.wav`. Summing the two for playback then plays every
//! remote word twice, a fraction of a second apart, which sounds like a big
//! empty room. This is an offline echo canceller over the finished tracks: a
//! short adaptive filter per frequency bin learns how the system track reaches
//! the mic (delay and room together), subtracts that estimate, and then turns
//! down whatever echo the filter could not model.
//!
//! Before that, the system track is lined up with where it lands in the mic.
//! The MacBook's own speakers are heard about 200 ms late, but a Bluetooth,
//! AirPlay or display speaker adds a lot more, and runs on its own clock, so
//! over an hour its delay drifts. The delay is found block by block through
//! the recording and followed, and the filter only has to model the room.

use realfft::num_complex::Complex32;
use realfft::RealFftPlanner;

const FRAME: usize = 1024;
const HOP: usize = FRAME / 2;
/// How far back the filter looks, in hops: 40 × 512 samples is about 430 ms
/// at 48 kHz, enough for the output buffer, the speaker, the room, and the
/// input buffer together.
const TAPS: usize = 40;
const STEP: f32 = 0.5;
/// Least gain the suppressor applies to a bin, so speech under the echo is
/// thinned rather than gated into silence.
const FLOOR: f32 = 0.05;
/// How much more than its estimate the echo is assumed to be when deciding
/// how far to turn a bin down; the filter undershoots more often than not.
const OVERESTIMATE: f32 = 2.0;

/// Rate the delay search runs at; speech correlates well enough below 4 kHz.
const SEARCH_RATE: f64 = 8_000.0;
/// Each delay estimate looks at this much audio, and estimates are this far
/// apart.
const BLOCK_SECONDS: f64 = 8.0;
const BLOCK_STEP_SECONDS: f64 = 4.0;
/// Longest delay looked for: AirPlay buffers about two seconds.
const MAX_DELAY_SECONDS: f64 = 2.5;
/// A block's peak must stand this far above the rest of the correlation, in
/// RMS, to count. Unrelated audio, as with headphones, peaks around 4 to 5.
const CLEAR: f32 = 8.0;
/// Below this RMS a block is taken as silent on that side.
const QUIET: f32 = 1e-3;
/// Each lag the search finds is then measured again at full rate, to a
/// fraction of a sample, over this much audio and this often: a lag off by a
/// few samples, or wobbling from one estimate to the next, leaves the filter
/// chasing a moving target and lets most of the echo through.
const REFINE_SECONDS: f64 = 0.5;
/// How far either side of the search's lag the full-rate match looks; the
/// search is only good to a few decimated samples, and less when the delay
/// moves inside one of its blocks.
const REFINE_MARGIN_SECONDS: f64 = 0.005;
/// The full-rate measurements are made twice, the second time following the
/// drift the first one found.
const REFINE_PASSES: usize = 2;
/// Each lag is replaced by a straight line fitted through this many
/// measurements either side of it: a clock drifts smoothly, and one
/// measurement on its own wobbles by a tenth of a sample or so.
const SMOOTH: usize = 8;
/// Samples of reference kept ahead of the found delay, so the direct path
/// sits inside the filter rather than at its very edge.
const LEAD: f64 = (2 * HOP) as f64;

/// The microphone with the reference's echo removed. Both are mono at
/// `rate`; the result is as long as `mic`.
pub fn cancel(mic: &[f32], reference: &[f32], rate: u32) -> Vec<f32> {
    if mic.len() < FRAME {
        return mic.to_vec();
    }
    let delays = delays(mic, reference, rate);
    let mut planner = RealFftPlanner::<f32>::new();
    let forward = planner.plan_fft_forward(FRAME);
    let inverse = planner.plan_fft_inverse(FRAME);
    let bins = FRAME / 2 + 1;
    // A periodic Hann window's square root, for analysis and synthesis
    // alike: the two multiply back to Hann, which sums to one at half overlap.
    let window: Vec<f32> = (0..FRAME)
        .map(|i| (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / FRAME as f32).cos()).sqrt())
        .collect();

    let frames = (mic.len() - FRAME) / HOP + 1;
    let mut weights = vec![Complex32::default(); TAPS * bins];
    // The last TAPS reference spectra, newest at `head`.
    let mut history = vec![Complex32::default(); TAPS * bins];
    let mut head = 0;
    let mut power = vec![0f32; bins];
    let mut out = vec![0f32; mic.len()];

    let mut time = vec![0f32; FRAME];
    let mut mic_spectrum = vec![Complex32::default(); bins];
    let mut estimate = vec![Complex32::default(); bins];
    let mut scratch = forward.make_scratch_vec();

    let mut analyse = |sample: &dyn Fn(usize) -> f32, start: usize, spectrum: &mut [Complex32], time: &mut [f32]| {
        for (i, slot) in time.iter_mut().enumerate() {
            *slot = sample(start + i) * window[i];
        }
        forward.process_with_scratch(time, spectrum, &mut scratch).expect("forward fft");
    };

    for frame in 0..frames {
        let start = frame * HOP;
        head = (head + TAPS - 1) % TAPS;
        // No echo found leaves this at zero: the reference as recorded.
        let delay = (lag_at(&delays, start) - LEAD).max(0.0);
        analyse(
            &|t: usize| sample_at(reference, t as f64 - delay),
            start,
            &mut history[head * bins..(head + 1) * bins],
            &mut time,
        );
        analyse(&|t: usize| mic.get(t).copied().unwrap_or(0.0), start, &mut mic_spectrum, &mut time);

        for bin in 0..bins {
            let mut y = Complex32::default();
            let mut energy = 0.0;
            for tap in 0..TAPS {
                let x = history[((head + tap) % TAPS) * bins + bin];
                y += weights[tap * bins + bin] * x;
                energy += x.norm_sqr();
            }
            let error = mic_spectrum[bin] - y;
            // Normalised by the reference energy, held up so a sudden quiet
            // after loud speech does not blow the step size up.
            power[bin] = (power[bin] * 0.99).max(energy);
            let step = STEP / (power[bin] + 1e-3);
            for tap in 0..TAPS {
                let x = history[((head + tap) % TAPS) * bins + bin];
                weights[tap * bins + bin] += x.conj() * error * step;
            }
            let residual = error.norm_sqr();
            let gain = (1.0 - OVERESTIMATE * y.norm_sqr() / (residual + 1e-10)).clamp(FLOOR, 1.0);
            estimate[bin] = error * gain;
        }

        // A real signal's spectrum has no imaginary part at DC or Nyquist.
        estimate[0].im = 0.0;
        estimate[bins - 1].im = 0.0;
        inverse.process(&mut estimate, &mut time).expect("inverse fft");
        for (i, sample) in time.iter().enumerate() {
            if let Some(slot) = out.get_mut(start + i) {
                *slot += sample * window[i] / FRAME as f32;
            }
        }
    }
    out
}

/// Where the reference turns up in the mic, as (sample, lag in samples)
/// points through the recording, from blocks where both sides have sound and
/// the match is clear. Empty when nothing matched, as with headphones.
fn delays(mic: &[f32], reference: &[f32], rate: u32) -> Vec<(usize, f64)> {
    let coarse = search(mic, reference, rate);
    let (Some(&(first, _)), Some(&(last, _))) = (coarse.first(), coarse.last()) else {
        return coarse;
    };
    let length = (REFINE_SECONDS * rate as f64) as usize;
    let margin = (REFINE_MARGIN_SECONDS * rate as f64) as usize;
    let reach = (BLOCK_STEP_SECONDS * rate as f64 / 2.0) as usize;
    let mut planner = RealFftPlanner::<f32>::new();
    let mut guide = coarse;
    for _ in 0..REFINE_PASSES {
        let mut fine = Vec::new();
        let mut at = first.saturating_sub(reach);
        while at <= last + reach {
            let (before, after) = (at.saturating_sub(length / 2), at + length / 2);
            let drift = (lag_at(&guide, after) - lag_at(&guide, before)) / (after - before) as f64;
            let near = Near { lag: lag_at(&guide, at), drift, margin };
            if let Some(lag) = refine(mic, reference, at, length, near, &mut planner) {
                fine.push((at, lag));
            }
            at += length;
        }
        if fine.len() < 3 {
            break;
        }
        smooth(&mut fine);
        guide = fine;
    }
    guide
}

/// The coarse search: lags to a few samples, every few seconds, from
/// decimated audio.
fn search(mic: &[f32], reference: &[f32], rate: u32) -> Vec<(usize, f64)> {
    let factor = ((rate as f64 / SEARCH_RATE).round() as usize).max(1);
    let search_rate = rate as f64 / factor as f64;
    let mic = decimate(mic, factor);
    let reference = decimate(reference, factor);
    let block = (BLOCK_SECONDS * search_rate) as usize;
    let step = (BLOCK_STEP_SECONDS * search_rate) as usize;
    let max_lag = (MAX_DELAY_SECONDS * search_rate) as usize;
    let size = (block + max_lag).next_power_of_two();

    let mut planner = RealFftPlanner::<f32>::new();
    let forward = planner.plan_fft_forward(size);
    let inverse = planner.plan_fft_inverse(size);
    let mut mic_time = forward.make_input_vec();
    let mut reference_time = forward.make_input_vec();
    let mut mic_spectrum = forward.make_output_vec();
    let mut reference_spectrum = forward.make_output_vec();
    let mut correlation = inverse.make_output_vec();

    let mut found: Vec<(usize, f64)> = Vec::new();
    let mut start = 0;
    while start + block <= mic.len() {
        let mic_block = &mic[start..start + block];
        // The reference from `max_lag` before the block to its end, so index
        // k of the correlation is a lag of `max_lag - k`.
        reference_time.fill(0.0);
        for (i, slot) in reference_time[..block + max_lag].iter_mut().enumerate() {
            *slot = (start + i)
                .checked_sub(max_lag)
                .and_then(|at| reference.get(at))
                .copied()
                .unwrap_or(0.0);
        }
        if rms(mic_block) < QUIET || rms(&reference_time[max_lag..max_lag + block]) < QUIET {
            start += step;
            continue;
        }
        mic_time.fill(0.0);
        mic_time[..block].copy_from_slice(mic_block);
        forward.process(&mut mic_time, &mut mic_spectrum).expect("forward fft");
        forward.process(&mut reference_time, &mut reference_spectrum).expect("forward fft");
        // Phase only (GCC-PHAT): a sharp peak whatever the speech's spectrum.
        for (m, r) in mic_spectrum.iter_mut().zip(&reference_spectrum) {
            let cross = m.conj() * r;
            let magnitude = cross.norm();
            *m = if magnitude > 1e-12 { cross / magnitude } else { Complex32::default() };
        }
        let last = mic_spectrum.len() - 1;
        mic_spectrum[0].im = 0.0;
        mic_spectrum[last].im = 0.0;
        inverse.process(&mut mic_spectrum, &mut correlation).expect("inverse fft");

        let valid = &correlation[..=max_lag];
        let (peak_at, peak) = valid
            .iter()
            .copied()
            .enumerate()
            .fold((0, f32::MIN), |best, (k, v)| if v > best.1 { (k, v) } else { best });
        if peak > CLEAR * rms(valid) {
            found.push(((start + block / 2) * factor, ((max_lag - peak_at) * factor) as f64));
        }
        start += step;
    }

    // A median of three drops the odd block that matched the wrong thing.
    let lags: Vec<f64> = found.iter().map(|point| point.1).collect();
    for (i, point) in found.iter_mut().enumerate() {
        // Not at the ends, where a median of two would take the larger.
        let mut near = lags[i.saturating_sub(1)..(i + 2).min(lags.len())].to_vec();
        if near.len() == 3 {
            near.sort_by(|a, b| a.total_cmp(b));
            point.1 = near[1];
        }
    }
    found
}

/// Where to look for the reference in one full-rate measurement: about `lag`
/// samples late, give or take `margin`, and moving by `drift` samples per
/// sample.
#[derive(Clone, Copy)]
struct Near {
    lag: f64,
    drift: f64,
    margin: usize,
}

/// The lag at `at`, to a fraction of a sample, from `length` samples of mic
/// around it. None when either side is quiet there or the match is unclear.
fn refine(mic: &[f32], reference: &[f32], at: usize, length: usize, near: Near, planner: &mut RealFftPlanner<f32>) -> Option<f64> {
    let begin = at.checked_sub(length / 2)?;
    let mic_block = mic.get(begin..begin + length)?;
    let span = length + 2 * near.margin;
    let size = (span + 1).next_power_of_two();
    let forward = planner.plan_fft_forward(size);
    let inverse = planner.plan_fft_inverse(size);
    let mut mic_time = forward.make_input_vec();
    let mut reference_time = forward.make_input_vec();
    let mut mic_spectrum = forward.make_output_vec();
    let mut reference_spectrum = forward.make_output_vec();
    let mut correlation = inverse.make_output_vec();

    mic_time[..length].copy_from_slice(mic_block);
    // The reference from `margin` before the expected lag, stretched by the
    // drift so the match stays sharp across the block. Index k of the
    // correlation is then a lag of `whole + margin - k`.
    let whole = near.lag.round();
    let centre = (near.margin + length / 2) as f64;
    for (i, slot) in reference_time[..span].iter_mut().enumerate() {
        let i = i as f64;
        *slot = sample_at(reference, begin as f64 - whole - near.margin as f64 + i - near.drift * (i - centre));
    }
    if rms(mic_block) < QUIET || rms(&reference_time[near.margin..near.margin + length]) < QUIET {
        return None;
    }
    forward.process(&mut mic_time, &mut mic_spectrum).ok()?;
    forward.process(&mut reference_time, &mut reference_spectrum).ok()?;
    for (m, r) in mic_spectrum.iter_mut().zip(&reference_spectrum) {
        let cross = m.conj() * r;
        let magnitude = cross.norm();
        *m = if magnitude > 1e-12 { cross / magnitude } else { Complex32::default() };
    }
    let last = mic_spectrum.len() - 1;
    mic_spectrum[0].im = 0.0;
    mic_spectrum[last].im = 0.0;
    inverse.process(&mut mic_spectrum, &mut correlation).ok()?;

    let valid = &correlation[..=2 * near.margin];
    let (k, peak) = valid
        .iter()
        .copied()
        .enumerate()
        .fold((0, f32::MIN), |best, (k, v)| if v > best.1 { (k, v) } else { best });
    if peak <= CLEAR * rms(valid) {
        return None;
    }
    // A parabola through the peak and its neighbours finds where between
    // samples it really is.
    let fraction = match (k.checked_sub(1).map(|i| valid[i]), valid.get(k + 1)) {
        (Some(a), Some(&c)) => {
            let (a, b, c) = (a as f64, peak as f64, c as f64);
            let curve = a - 2.0 * b + c;
            if curve < 0.0 {
                0.5 * (a - c) / curve
            } else {
                0.0
            }
        }
        _ => 0.0,
    };
    Some(whole + near.margin as f64 - (k as f64 + fraction))
}

/// Each lag replaced by a least-squares line through it and its `SMOOTH`
/// neighbours either side, read at its own time.
fn smooth(points: &mut [(usize, f64)]) {
    let measured = points.to_vec();
    for (i, point) in points.iter_mut().enumerate() {
        let near = &measured[i.saturating_sub(SMOOTH)..(i + SMOOTH + 1).min(measured.len())];
        let n = near.len() as f64;
        let mean_t = near.iter().map(|p| p.0 as f64).sum::<f64>() / n;
        let mean_lag = near.iter().map(|p| p.1).sum::<f64>() / n;
        let spread: f64 = near.iter().map(|p| (p.0 as f64 - mean_t).powi(2)).sum();
        let together: f64 = near.iter().map(|p| (p.0 as f64 - mean_t) * (p.1 - mean_lag)).sum();
        let slope = if spread > 0.0 { together / spread } else { 0.0 };
        point.1 = mean_lag + slope * (point.0 as f64 - mean_t);
    }
}

/// The lag at sample `t`, straight between the points either side of it,
/// and beyond the first and last carried on along the line through the two
/// nearest: a drifting clock keeps drifting after the last clear match.
fn lag_at(points: &[(usize, f64)], t: usize) -> f64 {
    let line = |(t0, l0): (usize, f64), (t1, l1): (usize, f64)| l0 + (l1 - l0) * (t as f64 - t0 as f64) / (t1 as f64 - t0 as f64);
    match points {
        [] => 0.0,
        [(_, lag)] => *lag,
        _ => {
            let next = points.partition_point(|point| point.0 <= t).clamp(1, points.len() - 1);
            line(points[next - 1], points[next])
        }
    }
}

/// `signal` at a fractional position, zero outside it.
fn sample_at(signal: &[f32], position: f64) -> f32 {
    if position < 0.0 {
        return 0.0;
    }
    let index = position as usize;
    let fraction = (position - index as f64) as f32;
    let a = signal.get(index).copied().unwrap_or(0.0);
    let b = signal.get(index + 1).copied().unwrap_or(0.0);
    a + (b - a) * fraction
}

/// Every `factor` samples averaged into one: a rough low-pass, enough for
/// finding a delay.
fn decimate(signal: &[f32], factor: usize) -> Vec<f32> {
    if factor == 1 {
        return signal.to_vec();
    }
    signal
        .chunks(factor)
        .map(|chunk| chunk.iter().sum::<f32>() / chunk.len() as f32)
        .collect()
}

fn rms(x: &[f32]) -> f32 {
    if x.is_empty() {
        return 0.0;
    }
    (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A noise-like far end, deterministic so the test is too.
    fn far_end(len: usize) -> Vec<f32> {
        noise(len, 0x1234_5678)
    }

    fn noise(len: usize, seed: u32) -> Vec<f32> {
        let mut state = seed;
        (0..len)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                (state as f32 / u32::MAX as f32 - 0.5) * 0.4
            })
            .collect()
    }

    #[test]
    fn a_delayed_copy_of_the_far_end_is_removed() {
        let rate = 48_000;
        let system = far_end(rate * 6);
        // The speaker, 200 ms and two reflections later, quieter.
        let mut mic = vec![0f32; system.len()];
        for (i, slot) in mic.iter_mut().enumerate() {
            for (delay, gain) in [(9_600, 0.4), (10_500, 0.15), (12_000, 0.05)] {
                if i >= delay {
                    *slot += system[i - delay] * gain;
                }
            }
        }
        let cleaned = cancel(&mic, &system, rate as u32);
        assert_eq!(cleaned.len(), mic.len());
        // Judged once the filter has had a couple of seconds to learn.
        let tail = rate * 3..;
        assert!(
            rms(&cleaned[tail.clone()]) < rms(&mic[tail.clone()]) * 0.1,
            "{} vs {}",
            rms(&cleaned[tail.clone()]),
            rms(&mic[tail])
        );
    }

    #[test]
    fn the_near_end_survives_when_the_far_end_is_silent() {
        let rate = 48_000;
        let voice: Vec<f32> = (0..rate * 2)
            .map(|i| (i as f32 * 220.0 * std::f32::consts::TAU / rate as f32).sin() * 0.3)
            .collect();
        let silence = vec![0f32; voice.len()];
        let cleaned = cancel(&voice, &silence, rate as u32);
        let middle = rate / 2..rate * 3 / 2;
        let ratio = rms(&cleaned[middle.clone()]) / rms(&voice[middle]);
        assert!((ratio - 1.0).abs() < 0.02, "{ratio}");
    }

    /// The far end heard through a room: `delay(i)` samples late, fractional,
    /// plus two reflections.
    fn through_speaker(system: &[f32], delay: impl Fn(usize) -> f64) -> Vec<f32> {
        (0..system.len())
            .map(|i| {
                let at = i as f64 - delay(i);
                0.4 * sample_at(system, at) + 0.15 * sample_at(system, at - 900.0) + 0.05 * sample_at(system, at - 2_400.0)
            })
            .collect()
    }

    #[test]
    fn a_bluetooth_speakers_long_delay_is_found_and_removed() {
        let rate = 48_000;
        let system = far_end(rate * 20);
        // 200 ms of Mac and 600 ms of Bluetooth: beyond the filter alone.
        let mic = through_speaker(&system, |_| 38_400.0);
        let found = delays(&mic, &system, rate as u32);
        assert!(!found.is_empty());
        for (_, lag) in &found {
            assert!((lag - 38_400.0).abs() <= 12.0, "{lag}");
        }
        let cleaned = cancel(&mic, &system, rate as u32);
        let tail = rate * 12..;
        assert!(
            rms(&cleaned[tail.clone()]) < rms(&mic[tail.clone()]) * 0.1,
            "{} vs {}",
            rms(&cleaned[tail.clone()]),
            rms(&mic[tail])
        );
    }

    #[test]
    fn a_speaker_on_its_own_clock_is_followed_as_it_drifts() {
        let rate = 48_000;
        let system = far_end(rate * 40);
        // 900 ms growing by 0.05%: 20 ms over the recording, faster than a
        // real clock, so the test is short.
        let mic = through_speaker(&system, |i| 43_200.0 + i as f64 * 0.0005);
        let cleaned = cancel(&mic, &system, rate as u32);
        let tail = rate * 20..;
        assert!(
            rms(&cleaned[tail.clone()]) < rms(&mic[tail.clone()]) * 0.15,
            "{} vs {}",
            rms(&cleaned[tail.clone()]),
            rms(&mic[tail])
        );
    }

    #[test]
    fn a_real_clocks_drift_is_followed_to_a_fraction_of_a_sample() {
        let rate = 48_000;
        let system = far_end(rate * 40);
        // 20 parts per million, about what two crystals disagree by.
        let lag = |i: usize| 43_200.0 + i as f64 * 0.000_02;
        let mic = through_speaker(&system, lag);
        for (at, found) in delays(&mic, &system, rate as u32) {
            assert!((found - lag(at)).abs() < 0.5, "{found} at {at}, not {}", lag(at));
        }
        let cleaned = cancel(&mic, &system, rate as u32);
        let tail = rate * 20..;
        assert!(
            rms(&cleaned[tail.clone()]) < rms(&mic[tail.clone()]) * 0.05,
            "{} vs {}",
            rms(&cleaned[tail.clone()]),
            rms(&mic[tail])
        );
    }

    #[test]
    fn unrelated_audio_finds_no_delay() {
        let rate = 48_000;
        let system = far_end(rate * 20);
        let voice = noise(rate * 20, 0x9e37_79b9);
        assert!(delays(&voice, &system, rate as u32).is_empty());
    }
}

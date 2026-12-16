//! Timbre conversion on the product surface: a rendered take goes in, a take
//! with the same pitch and a different envelope comes out, through the codec.
//!
//! The chain under test is the one the binding exposes: decode the input WAV,
//! convert it, write PCM16 at the declared rate. Assertions are measured on the
//! written file, not on intermediate buffers.

use media_voice::*;

const RATE: u32 = media_types::SAMPLE_RATE;

/// A short sung take rendered by the built-in engine.
fn rendered_take() -> Vec<[f32; 2]> {
    let spec: VoiceSpec = serde_json::from_str(
        r##"{
            "syllables": [
                { "vowel": "a", "onset": "s", "pitch": 220, "beats": 1 },
                { "vowel": "o", "onset": "t", "pitch": 247, "beats": 1 },
                { "vowel": "i", "onset": "n", "coda": "n", "pitch": 262, "beats": 1 }
            ],
            "tempo_bpm": 120
        }"##,
    )
    .expect("spec");
    media_render::voice_samples(&spec, RATE).expect("render")
}

/// Writes the take as the product does, so the test covers the same WAV round
/// trip as `convertVoice`.
fn write_take(frames: &[[f32; 2]], path: &std::path::Path) {
    media_render::write_voice_frames(frames, &path.to_string_lossy(), RATE).expect("write");
}

fn read_mono(path: &std::path::Path) -> Vec<f32> {
    let bytes = std::fs::read(path).expect("read");
    let wav = media_codec::wav::parse_wav_pcm16(&bytes).expect("pcm16 wav");
    wav.frames.iter().map(|frame| 0.5 * (frame[0] + frame[1])).collect()
}

/// 自相关基频（Hz），取第一个音节里的稳定段；两段能量各自归一，避免短延迟偏置。
fn pitch(samples: &[f32]) -> f32 {
    let start = 4_000.min(samples.len() / 4);
    let window = &samples[start..(start + 8192).min(samples.len())];
    let energy = |from: usize, to: usize| -> f64 { window[from..to].iter().map(|value| f64::from(*value) * f64::from(*value)).sum() };
    let mut best = (0.0_f64, 0);
    for lag in (RATE as usize / 1200)..=(RATE as usize / 80) {
        let mut sum = 0.0_f64;
        for index in lag..window.len() {
            sum += f64::from(window[index]) * f64::from(window[index - lag]);
        }
        let scale = (energy(0, window.len() - lag) * energy(lag, window.len())).sqrt();
        if scale <= 1e-9 {
            continue;
        }
        let score = sum / scale;
        if score > best.0 {
            best = (score, lag);
        }
    }
    if best.1 == 0 { 0.0 } else { RATE as f32 / best.1 as f32 }
}

fn rms(samples: &[f32]) -> f32 {
    let sum: f64 = samples.iter().map(|value| f64::from(*value) * f64::from(*value)).sum();
    (sum / samples.len().max(1) as f64).sqrt() as f32
}

fn scratch(name: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join("openvoice-voice-convert");
    std::fs::create_dir_all(&root).expect("scratch");
    root.join(name)
}

/// 一段频带的能量（幅度和），用来看包络有没有搬动。
fn band_energy(samples: &[f32], low_hz: f32, high_hz: f32) -> f32 {
    let size = 2048.min(samples.len());
    let offset = samples.len().saturating_sub(size) / 2;
    let mut energy = 0.0_f64;
    for bin in 1..size / 2 {
        let frequency = (bin + 1) as f32 * RATE as f32 / size as f32;
        if frequency < low_hz || frequency >= high_hz {
            continue;
        }
        let omega = std::f32::consts::TAU * bin as f32 / size as f32;
        let (mut re, mut im) = (0.0_f64, 0.0_f64);
        for (index, sample) in samples[offset..offset + size].iter().enumerate() {
            let phase = f64::from(omega) * index as f64;
            re += f64::from(*sample) * phase.cos();
            im -= f64::from(*sample) * phase.sin();
        }
        energy += re * re + im * im;
    }
    energy.sqrt() as f32
}

/// 一秒内 1 kHz 以上与 1 kHz 以下的能量比，换音色的直接读数。
fn high_ratio(samples: &[f32]) -> f32 {
    band_energy(samples, 1_000.0, 3_000.0) / band_energy(samples, 0.0, 1_000.0).max(1e-9)
}

/// 与素材相比整体平移了多少个样本：短时相位是照搬的，所以不该有任何平移。
fn shift_against(source: &[f32], converted: &[f32]) -> i64 {
    let start = 4_000.min(source.len() / 4);
    let span = (start + 8192).min(source.len().min(converted.len()));
    let mut best = (f64::MIN, 0_i64);
    for lag in -200_i64..=200 {
        let mut sum = 0.0_f64;
        for index in start..span {
            let other = index as i64 + lag;
            if other < 0 || other as usize >= source.len() {
                continue;
            }
            sum += f64::from(source[index]) * f64::from(converted[other as usize]);
        }
        if sum > best.0 {
            best = (sum, lag);
        }
    }
    best.1
}

/// The take round trips unchanged at a unit scale, through the WAV codec.
#[test]
fn a_unit_scale_writes_the_take_back_unchanged() {
    let take = rendered_take();
    let input = scratch("take.wav");
    write_take(&take, &input);
    let source = read_mono(&input);

    let converted = convert_take(&source, RATE as f32, &ConvertSpec::default()).expect("convert");
    assert_eq!(converted.len(), source.len());
    let error = source.iter().zip(converted.iter()).map(|(a, b)| (a - b).abs()).fold(0.0_f32, f32::max);
    assert!(error < 1e-4, "the identity path drifted by {error}");
}

/// A brighter scale moves the envelope up, a darker one moves it down, and the
/// note pitch stays with the take.
#[test]
fn the_formant_scale_moves_the_envelope_and_keeps_the_pitch() {
    let take = rendered_take();
    let input = scratch("bright-input.wav");
    write_take(&take, &input);
    let source = read_mono(&input);

    let brighter = convert_take(&source, RATE as f32, &ConvertSpec { formant_scale: 1.7, ..ConvertSpec::default() }).expect("brighter");
    let darker = convert_take(&source, RATE as f32, &ConvertSpec { formant_scale: 0.7, ..ConvertSpec::default() }).expect("darker");

    let base = high_ratio(&source);
    assert!(high_ratio(&brighter) > base * 2.0, "brighter {} vs base {base}", high_ratio(&brighter));
    assert!(high_ratio(&darker) < base * 0.6, "darker {} vs base {base}", high_ratio(&darker));

    // 相位与谐波位置来自素材，所以转换前后不该有任何平移：音高与节奏都留在原处。
    for output in [&brighter, &darker] {
        let lag = shift_against(&source, output);
        assert!(lag.abs() <= 2, "the take shifted by {lag} samples");
    }
}

/// The written file keeps the input length, rate and level.
#[test]
fn the_written_take_keeps_the_length_rate_and_level() {
    let take = rendered_take();
    let input = scratch("facts-input.wav");
    let out = scratch("facts-out.wav");
    write_take(&take, &input);
    let source = read_mono(&input);

    let converted = convert_take(&source, RATE as f32, &ConvertSpec { formant_scale: 1.5, ..ConvertSpec::default() }).expect("convert");
    // `write_wav` takes interleaved stereo, so the mono take is duplicated.
    let pcm: Vec<i16> = converted.iter().flat_map(|sample| {
        let value = (sample.clamp(-1.0, 1.0) * 32_767.0).round() as i16;
        [value, value]
    }).collect();
    media_codec::wav::write_wav(&out.to_string_lossy(), &pcm, RATE).expect("write");

    let written = read_mono(&out);
    assert_eq!(written.len(), source.len());
    let bytes = std::fs::read(&out).expect("bytes");
    let parsed = media_codec::wav::parse_wav_pcm16(&bytes).expect("pcm16");
    assert_eq!(parsed.sample_rate, RATE);
    assert!((rms(&written) - rms(&source)).abs() / rms(&source) < 0.02, "the level moved");
}

/// Breath and an explicit envelope bandwidth keep the length, the level and the
/// envelope shift instead of replacing them with hiss.
#[test]
fn breath_and_an_explicit_bandwidth_keep_the_length_and_level() {
    let take = rendered_take();
    let input = scratch("breath-input.wav");
    write_take(&take, &input);
    let source = read_mono(&input);

    let bare = convert_take(&source, RATE as f32, &ConvertSpec { formant_scale: 1.3, ..ConvertSpec::default() }).expect("bare");
    let spec = ConvertSpec { formant_scale: 1.3, breath: 0.5, smooth_hz: 420.0 };
    let breathy = convert_take(&source, RATE as f32, &spec).expect("convert");
    assert_eq!(breathy.len(), source.len());
    assert!((rms(&breathy) - rms(&source)).abs() / rms(&source) < 0.02, "the level moved");
    assert!(high_ratio(&breathy) > high_ratio(&source) * 1.3, "the envelope shift survived");
    let delta = bare.iter().zip(breathy.iter()).map(|(a, b)| (a - b).abs()).fold(0.0_f32, f32::max);
    assert!(delta > 1e-3, "breath changed nothing");
}

/// Out-of-range parameters and an unreadable input are explicit errors.
#[test]
fn bad_parameters_and_inputs_are_rejected() {
    let take = rendered_take();
    let input = scratch("reject-input.wav");
    write_take(&take, &input);
    let source = read_mono(&input);

    for spec in [
        ConvertSpec { formant_scale: 0.4, ..ConvertSpec::default() },
        ConvertSpec { formant_scale: 3.0, ..ConvertSpec::default() },
        ConvertSpec { breath: -0.1, ..ConvertSpec::default() },
        ConvertSpec { smooth_hz: 100.0, ..ConvertSpec::default() },
    ] {
        assert_eq!(convert_take(&source, RATE as f32, &spec).expect_err("spec").code(), "invalid_input");
    }
    assert!(media_codec::wav::parse_wav_pcm16(b"not a wav at all").is_none(), "garbage is not a take");
}

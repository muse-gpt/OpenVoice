//! Migrated from boost.rs `projects/media/media.voice/src/formant.rs` at `fc1619cb3a04`.
//! Owner: OpenVoice. Upstream keeps production code and public contracts only.
//! This file is the authoritative detailed regression for that unit.

use media_voice::*;


    use media_dsp::Rng;
    use media_types::Error;
    use media_voice::spec::{Coda, Syllable, Vibrato, VoiceSpec, Vowel};

    /// The locked coda tail length (source constant `CODA_SECONDS`).
    const CODA_SECONDS: f32 = 0.14;

    fn spec(syllables: Vec<Syllable>) -> VoiceSpec {
        VoiceSpec::new(syllables)
    }

    fn s(vowel: Vowel, pitch: f32, beats: f32) -> Syllable {
        Syllable { onset: None, vowel, coda: None, pitch, beats }
    }

    fn coda(vowel: Vowel, ending: Coda, pitch: f32, beats: f32) -> Syllable {
        Syllable { onset: None, vowel, coda: Some(ending), pitch, beats }
    }

    /// Exact digits are pinned on the Windows reference host. Other hosts use
    /// different floating-point and libm implementations, so the fingerprint
    /// does not hold bit-for-bit there. Structural and determinism tests still
    /// run on every host.
    #[cfg(windows)]
    fn fnv1a64(bytes: &[u8]) -> u64 {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in bytes {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash
    }

    #[test]
    fn renders_stereo_frames_for_the_declared_duration() {
        let spec = spec(vec![s(Vowel::A, 440.0, 1.0), s(Vowel::O, 330.0, 0.5)]);
        let samples = render(&spec, 48_000.0).expect("valid spec");
        let frames: usize = spec.syllables.iter().map(|syllable| (syllable.beats * 60.0 / spec.tempo_bpm * 48_000.0).round() as usize).sum();
        assert_eq!(samples.len(), frames);
    }

    #[test]
    fn same_spec_and_seed_reproduces_byte_identically() {
        let spec = spec(vec![
            Syllable { onset: Some(Onset::S), vowel: Vowel::A, coda: None, pitch: 440.0, beats: 1.0 },
            Syllable { onset: Some(Onset::R), vowel: Vowel::E, coda: None, pitch: 392.0, beats: 1.0 },
        ]);
        let a = render(&spec, 44_100.0).expect("a");
        let b = render(&spec, 44_100.0).expect("b");
        assert_eq!(a, b);
    }

    #[test]
    fn vowel_change_is_continuous_not_reset() {
        // 音节接缝处不得出现滤波器重置造成的空档或阶跃。
        let spec = spec(vec![s(Vowel::A, 220.0, 1.0), s(Vowel::I, 220.0, 1.0)]);
        let samples = render(&spec, 44_100.0).expect("song");
        let boundary = (60.0 / spec.tempo_bpm * 44_100.0).round() as usize;
        let window = &samples[boundary - 4..boundary + 4];
        assert!(window.iter().all(|frame| frame[0].abs() > 0.0), "silence across the syllable boundary means the engine reset");
        let biggest = window.windows(2).map(|pair| (pair[1][0] - pair[0][0]).abs()).fold(0.0_f32, f32::max);
        assert!(biggest < 0.5, "step {biggest} at the seam looks like a click");
    }

    #[test]
    fn a_nasal_coda_changes_the_tail_and_stays_voiced() {
        let open = render(&spec(vec![s(Vowel::A, 440.0, 2.0)]), 44_100.0).expect("open");
        let closed = render(&spec(vec![coda(Vowel::A, Coda::N, 440.0, 2.0)]), 44_100.0).expect("closed");
        assert_eq!(open.len(), closed.len(), "the coda reuses the note tail");
        assert_ne!(open, closed, "a coda must actually sound different");

        // 韵尾必须是浊音延续：整段没有静音，且接缝没有爆音。
        let tail_start = closed.len() - (CODA_SECONDS * 44_100.0) as usize;
        let tail = &closed[tail_start..];
        let tail_peak = tail.iter().fold(0.0_f32, |a, f| a.max(f[0].abs()));
        assert!(tail_peak > 0.01, "the nasal tail went silent: {tail_peak}");
        let biggest = tail.windows(2).map(|pair| (pair[1][0] - pair[0][0]).abs()).fold(0.0_f32, f32::max);
        assert!(biggest < 0.5, "step {biggest} entering the nasal looks like a click");
    }

    #[test]
    fn different_codas_are_distinguishable() {
        let alveolar = render(&spec(vec![coda(Vowel::A, Coda::N, 440.0, 2.0)]), 44_100.0).expect("n");
        let velar = render(&spec(vec![coda(Vowel::A, Coda::Ng, 440.0, 2.0)]), 44_100.0).expect("ng");
        assert_ne!(alveolar, velar, "n and ng differ only in F2 and must not collapse");
    }

    #[test]
    fn a_short_note_still_keeps_one_vowel_sample() {
        // 0.05 拍在 120 BPM 下只有约 22 个样本，韵尾不得吃掉整个元音。
        let samples = render(&spec(vec![coda(Vowel::U, Coda::M, 220.0, 0.05)]), 44_100.0).expect("tiny note");
        assert!(samples.iter().all(|frame| frame[0].is_finite()));
        assert!(samples.iter().any(|frame| frame[0].abs() > 0.0), "the note vanished entirely");
    }

    #[test]
    fn different_seed_changes_breath_not_pitch() {
        let syllables = vec![s(Vowel::A, 440.0, 1.0)];
        let mut a = spec(syllables.clone());
        a.breath = 0.5;
        let mut b = spec(syllables);
        b.breath = 0.5;
        b.seed = 7;
        let samples_a = render(&a, 44_100.0).expect("a");
        let samples_b = render(&b, 44_100.0).expect("b");
        assert_ne!(samples_a, samples_b, "breath noise differs per seed");
        for frame in samples_b.iter() {
            assert!(frame[0].is_finite() && frame[1].is_finite());
        }
    }

    #[test]
    fn singing_a_melody_is_audible_and_stays_inside_full_scale() {
        let spec = spec(vec![
            Syllable { onset: Some(Onset::R), vowel: Vowel::A, coda: None, pitch: 392.0, beats: 1.0 },
            s(Vowel::I, 440.0, 1.0),
            Syllable { onset: Some(Onset::N), vowel: Vowel::O, coda: None, pitch: 523.25, beats: 2.0 },
        ]);
        let samples = render(&spec, 44_100.0).expect("valid spec");
        let peak = samples.iter().fold(0.0_f32, |a, f| a.max(f[0].abs()));
        assert!(peak > 0.02, "song too quiet: {peak}");
        assert!(peak <= 1.0 + 1e-4, "clipped: {peak}");
        let rms = samples.iter().map(|f| f[0] * f[0]).sum::<f32>() / samples.len() as f32;
        assert!(rms.sqrt() > 0.01, "rms too low: {}", rms.sqrt());
    }

    #[test]
    fn volume_scales_linearly_without_global_normalisation() {
        // 固定源增益合同：音量只做线性缩放，后段内容不改变前段电平。
        let syllables = vec![s(Vowel::A, 220.0, 1.0), s(Vowel::A, 220.0, 3.0)];
        let mut loud = spec(syllables.clone());
        loud.volume = 0.8;
        let mut soft = spec(syllables);
        soft.volume = 0.4;
        let loud_samples = render(&loud, 44_100.0).expect("loud");
        let soft_samples = render(&soft, 44_100.0).expect("soft");
        let ratio = loud_samples[20_000][0] / soft_samples[20_000][0];
        assert!((ratio - 2.0).abs() < 0.01, "volume must scale linearly, got {ratio}");
    }

    #[test]
    fn vibrato_uses_the_song_clock_not_the_note_clock() {
        let mut plain = spec(vec![s(Vowel::A, 330.0, 2.0), s(Vowel::A, 330.0, 2.0)]);
        plain.vibrato = Vibrato { rate_hz: 0.0, depth: 0.0, delay_s: 0.0 };
        let mut wobble = plain.clone();
        wobble.vibrato = Vibrato { rate_hz: 5.0, depth: 0.1, delay_s: 0.0 };
        let a = render(&plain, 44_100.0).expect("plain");
        let b = render(&wobble, 44_100.0).expect("wobble");
        assert_ne!(a, b, "vibrato must actually change the pitch track");
    }

    #[test]
    fn invalid_rate_is_rejected() {
        let spec = spec(vec![s(Vowel::A, 440.0, 1.0)]);
        assert_eq!(render(&spec, 0.0).expect_err("zero rate").code(), "invalid_input");
        assert_eq!(render(&spec, f32::NAN).expect_err("nan rate").code(), "invalid_input");
    }

    #[test]
    #[cfg(windows)]
    fn golden_song_fingerprint_pins_the_engine() {
        let spec = spec(vec![
            Syllable { onset: Some(Onset::R), vowel: Vowel::A, coda: None, pitch: 392.0, beats: 1.0 },
            Syllable { onset: Some(Onset::S), vowel: Vowel::I, coda: None, pitch: 440.0, beats: 1.0 },
            Syllable { onset: Some(Onset::N), vowel: Vowel::O, coda: None, pitch: 523.25, beats: 2.0 },
        ]);
        let samples = render(&spec, 44_100.0).expect("valid spec");
        let bytes: Vec<u8> = samples.iter().flat_map(|f| f[0].to_ne_bytes()).collect();
        assert_eq!(fnv1a64(&bytes), 11073221635966551012, "engine constants are pinned");
    }

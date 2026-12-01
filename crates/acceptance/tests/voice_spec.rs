//! Migrated from boost.rs `projects/media/media.voice/src/spec.rs` at `fc1619cb3a04`.
//! Owner: OpenVoice. Upstream keeps production code and public contracts only.
//! This file is the authoritative detailed regression for that unit.

use media_voice::*;


    use media_types::Error;
    use serde::{Deserialize, Serialize};
    fn syllable(vowel: Vowel, pitch: f32, beats: f32) -> Syllable {
        Syllable { onset: None, vowel, coda: None, pitch, beats }
    }

    #[test]
    fn vowel_and_onset_parse_kebab_and_reject_unknown() {
        for vowel in [Vowel::A, Vowel::E, Vowel::I, Vowel::O, Vowel::U] {
            assert_eq!(Vowel::parse(vowel.as_str()).expect("parses"), vowel);
        }
        assert_eq!(Vowel::parse("x").unwrap_err().code(), "invalid_input");
        for onset in [Onset::S, Onset::T, Onset::N, Onset::R, Onset::W, Onset::Y, Onset::F] {
            assert_eq!(Onset::parse(onset.as_str()).expect("parses"), onset);
        }
        assert_eq!(Onset::parse("q").unwrap_err().code(), "invalid_input");
    }

    #[test]
    fn coda_parses_kebab_and_rejects_unknown() {
        for coda in [Coda::N, Coda::M, Coda::Ng] {
            assert_eq!(Coda::parse(coda.as_str()).expect("parses"), coda);
        }
        assert_eq!(Coda::parse("p").unwrap_err().code(), "invalid_input");
        // F1 落在鼻腔低频共振，F3 保持与元音同样的三阶声道。
        assert_eq!(Coda::N.formants(), [250.0, 1000.0, 2400.0]);
        assert!(Coda::ALL.iter().all(|coda| coda.formants()[2] > 2000.0));
    }

    #[test]
    fn formant_table_matches_reference_values() {
        assert_eq!(Vowel::A.formants(), [800.0, 1200.0, 2550.0]);
        assert_eq!(Vowel::I.formants(), [300.0, 2300.0, 3000.0]);
        assert_eq!(Vowel::U.formants(), [325.0, 850.0, 2350.0]);
    }

    #[test]
    fn validate_rejects_empty_out_of_range_and_non_finite() {
        let spec = VoiceSpec::new(vec![syllable(Vowel::A, 440.0, 1.0)]);
        assert!(spec.validate().is_ok());
        // 空歌词
        let empty = VoiceSpec::default();
        assert_eq!(empty.validate().unwrap_err().code(), "invalid_input");
        // 音高越界
        let mut bad = spec.clone();
        bad.syllables[0].pitch = 20.0;
        assert_eq!(bad.validate().unwrap_err().code(), "invalid_input");
        // 时值越界
        let mut bad = spec.clone();
        bad.syllables[0].beats = 9.0;
        assert_eq!(bad.validate().unwrap_err().code(), "invalid_input");
        // 非有限值
        let mut bad = spec.clone();
        bad.syllables[0].pitch = f32::NAN;
        assert_eq!(bad.validate().unwrap_err().code(), "invalid_input");
        // 音量越界
        let mut bad = spec.clone();
        bad.volume = 1.5;
        assert_eq!(bad.validate().unwrap_err().code(), "invalid_input");
        // 呼吸越界
        let mut bad = spec.clone();
        bad.breath = -0.1;
        assert_eq!(bad.validate().unwrap_err().code(), "invalid_input");
    }

    #[test]
    fn duration_is_derived_from_beats_and_tempo() {
        let spec = VoiceSpec::new(vec![syllable(Vowel::A, 440.0, 2.0), syllable(Vowel::O, 330.0, 1.0)]);
        assert!((spec.duration_seconds() - 1.5).abs() < 1e-5);
    }

    #[test]
    fn wire_shape_is_snake_case_and_rejects_unknown_keys() {
        let spec: VoiceSpec = serde_json::from_str(
            r#"{
                "syllables": [{ "onset": "r", "vowel": "a", "pitch": 392.0, "beats": 1.0 }],
                "tempo_bpm": 96.0,
                "vibrato": { "rate_hz": 5.0, "depth": 0.03, "delay_s": 0.2 },
                "breath": 0.12,
                "volume": 0.7,
                "seed": 9
            }"#,
        )
        .expect("snake_case wire shape");
        assert!((spec.tempo_bpm - 96.0).abs() < 1e-6);
        assert!((spec.vibrato.rate_hz - 5.0).abs() < 1e-6);
        assert!((spec.vibrato.delay_s - 0.2).abs() < 1e-6);
        assert_eq!(spec.seed, 9);
        // 域层不接受 JS 风格键：绑定必须自己做映射，拼错必须显式报错。
        let error = serde_json::from_str::<VoiceSpec>(r#"{ "syllables": [], "tempoBpm": 96.0 }"#)
            .expect_err("camelCase keys are not part of the domain wire shape");
        assert!(error.to_string().contains("tempoBpm"), "{error}");
    }

    #[test]
    fn serialises_back_to_the_same_snake_case_keys() {
        let mut spec = VoiceSpec::new(vec![syllable(Vowel::E, 330.0, 1.0)]);
        spec.tempo_bpm = 100.0;
        let json = serde_json::to_string(&spec).expect("serialisable");
        for key in ["tempo_bpm", "syllables", "vibrato", "breath", "volume", "seed"] {
            assert!(json.contains(&format!("\"{key}\"")), "missing {key} in {json}");
        }
        let back: VoiceSpec = serde_json::from_str(&json).expect("round trip");
        assert!((back.tempo_bpm - 100.0).abs() < 1e-6);
    }

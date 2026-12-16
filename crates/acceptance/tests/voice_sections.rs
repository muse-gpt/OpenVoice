//! Owner: OpenVoice. Detailed regressions for song sections: the rate and the
//! level that change from a syllable on, the alignment that agrees and the
//! rejections.

use media_render::voice_samples;
use media_voice::{Section, Syllable, VoiceSpec, Vowel};

fn syllable(beats: f32) -> Syllable {
    Syllable { onset: None, vowel: Vowel::A, coda: None, pitch: 220.0, beats }
}

fn song(beats: &[f32]) -> VoiceSpec {
    VoiceSpec::new(beats.iter().map(|beats| syllable(*beats)).collect())
}

#[test]
fn a_section_changes_the_rate_from_its_syllable() {
    let mut spec = song(&[1.0, 1.0]);
    spec.sections = vec![Section { from: 1, tempo_bpm: Some(240.0), volume: None, formant_scale: None }];
    let aligned = spec.align().expect("valid");
    assert!((aligned.syllables[1].start - 0.5).abs() < 1e-6);
    assert!((aligned.syllables[1].end - 0.75).abs() < 1e-6, "第二段按两倍速");
    assert!((aligned.duration - 0.75).abs() < 1e-6, "对齐时长与整首一致");

    let samples = voice_samples(&spec, 8_000).expect("render");
    assert_eq!(samples.len(), 6_000, "渲染长度跟着段落速率");
}

#[test]
fn a_section_changes_the_level_from_its_syllable() {
    let mut spec = song(&[1.0, 1.0]);
    spec.sections = vec![Section { from: 1, tempo_bpm: None, volume: Some(0.2), formant_scale: None }];
    let samples = voice_samples(&spec, 8_000).expect("render");
    let peak = |range: std::ops::Range<usize>| samples[range].iter().fold(0.0_f32, |peak, frame| peak.max(frame[0].abs()));
    let first = peak(0_usize..4_000);
    let second = peak(4_000..samples.len());
    assert!(first > 0.05, "第一段照常发声: {first}");
    assert!((second / first - 0.2).abs() < 0.05, "第二段按自己的音量缩小: {} vs {first}", second);
}

#[test]
fn invalid_sections_are_rejected_on_both_paths() {
    let mut past = song(&[1.0]);
    past.sections = vec![Section { from: 1, tempo_bpm: Some(240.0), volume: None, formant_scale: None }];
    let error = past.validate().expect_err("段落起点超出歌词");
    assert_eq!(error.code(), "invalid_input");
    assert!(error.to_string().contains("outside the lyric"), "{error}");
    assert!(voice_samples(&past, 8_000).is_err(), "渲染路径同样拒绝");

    let mut empty = song(&[1.0, 1.0]);
    empty.sections = vec![Section { from: 1, tempo_bpm: None, volume: None, formant_scale: None }];
    assert_eq!(empty.validate().expect_err("空段落").code(), "invalid_input");

    let mut unsorted = song(&[1.0, 1.0]);
    unsorted.sections = vec![
        Section { from: 1, tempo_bpm: Some(60.0), volume: None, formant_scale: None },
        Section { from: 1, tempo_bpm: Some(120.0), volume: None, formant_scale: None },
    ];
    assert_eq!(unsorted.validate().expect_err("同一起点两段").code(), "invalid_input");

    let mut loud = song(&[1.0]);
    loud.sections = vec![Section { from: 0, tempo_bpm: None, volume: Some(2.0), formant_scale: None }];
    assert_eq!(loud.validate().expect_err("音量越界").code(), "invalid_input");

    // 没有段落时这个字段不上线。
    let json = serde_json::to_string(&song(&[1.0])).expect("json");
    assert!(!json.contains("sections"), "{json}");
}

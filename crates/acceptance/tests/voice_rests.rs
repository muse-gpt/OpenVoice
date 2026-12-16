//! Owner: OpenVoice. Detailed regressions for breath rests: the exact silent
//! gap, the shifted alignment, the tail rest, the rendered length and the
//! rejections.

use media_render::voice_samples;
use media_voice::{Rest, Syllable, VoiceSpec, Vowel};

fn syllable(beats: f32) -> Syllable {
    Syllable { onset: None, vowel: Vowel::A, coda: None, pitch: 220.0, beats }
}

fn song(beats: &[f32]) -> VoiceSpec {
    VoiceSpec::new(beats.iter().map(|beats| syllable(*beats)).collect())
}

#[test]
fn a_rest_is_silent_and_pushes_the_timeline() {
    let mut spec = song(&[1.0, 1.0]);
    spec.rests = vec![Rest { before: 1, beats: 1.0 }];
    let aligned = spec.align().expect("valid");
    assert!((aligned.syllables[1].start - 1.0).abs() < 1e-6, "换气一拍把第二个音节推到一秒");
    assert!((aligned.duration - 1.5).abs() < 1e-6, "换气算进整首时长");

    let samples = voice_samples(&spec, 8_000).expect("render");
    assert_eq!(samples.len(), 12_000, "两拍音节加一拍换气");
    assert!(samples[4_000..8_000].iter().all(|frame| *frame == [0.0, 0.0]), "换气是纯静音");
    assert!(samples[..4_000].iter().any(|frame| frame[0] != 0.0), "换气之前有声音");
    assert!(samples[8_000..].iter().any(|frame| frame[0] != 0.0), "换气之后还有声音");
}

#[test]
fn a_tail_rest_extends_the_delivery_and_stays_silent() {
    let mut spec = song(&[1.0]);
    spec.rests = vec![Rest { before: 1, beats: 2.0 }];
    assert!((spec.duration_seconds() - 1.5).abs() < 1e-6, "一拍音节加两拍收尾");
    let samples = voice_samples(&spec, 8_000).expect("render");
    assert_eq!(samples.len(), 12_000);
    assert!(samples[4_000..].iter().all(|frame| *frame == [0.0, 0.0]), "收尾换气保持静音");
}

#[test]
fn invalid_rests_are_rejected_on_both_paths() {
    let mut past = song(&[1.0]);
    past.rests = vec![Rest { before: 2, beats: 1.0 }];
    let error = past.validate().expect_err("换气点超出歌词");
    assert_eq!(error.code(), "invalid_input");
    assert!(error.to_string().contains("before syllable 2"), "{error}");
    assert!(voice_samples(&past, 8_000).is_err(), "渲染路径同样拒绝");

    let mut zero = song(&[1.0]);
    zero.rests = vec![Rest { before: 0, beats: 0.0 }];
    assert_eq!(zero.validate().expect_err("零拍换气").code(), "invalid_input");

    let mut duplicate = song(&[1.0]);
    duplicate.rests = vec![Rest { before: 1, beats: 1.0 }, Rest { before: 1, beats: 0.5 }];
    assert_eq!(duplicate.validate().expect_err("同一位置两处换气").code(), "invalid_input");

    // 没有换气的歌，JSON 里不出现这个字段。
    let json = serde_json::to_string(&song(&[1.0])).expect("json");
    assert!(!json.contains("rests"), "{json}");
}

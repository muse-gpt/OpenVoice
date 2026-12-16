//! Owner: OpenVoice. Detailed regressions for word-level alignment: the exact
//! syllable grid, the grouped words, the tempo scaling and the rejections.

use media_voice::{Syllable, VoiceSpec, Vowel, WordSpan};

fn syllable(beats: f32) -> Syllable {
    Syllable { onset: None, vowel: Vowel::A, coda: None, pitch: 220.0, beats }
}

fn song(beats: &[f32]) -> VoiceSpec {
    VoiceSpec::new(beats.iter().map(|beats| syllable(*beats)).collect())
}

#[test]
fn words_land_on_the_syllable_grid() {
    let mut spec = song(&[1.0, 1.0, 1.0, 1.0]);
    spec.words = vec![WordSpan { text: "春风".into(), syllables: 2 }, WordSpan { text: "十里".into(), syllables: 2 }];
    let aligned = spec.align().expect("valid");
    assert_eq!(aligned.syllables.len(), 4);
    assert!((aligned.syllables[0].start - 0.0).abs() < 1e-6);
    assert!((aligned.syllables[0].end - 0.5).abs() < 1e-6, "120 BPM 一拍半秒");
    assert!((aligned.syllables[3].end - 2.0).abs() < 1e-6);
    assert_eq!(aligned.words.len(), 2);
    assert_eq!(aligned.words[0].syllables, 0..2);
    assert!((aligned.words[0].start - 0.0).abs() < 1e-6);
    assert!((aligned.words[0].end - 1.0).abs() < 1e-6);
    assert!((aligned.words[1].start - 1.0).abs() < 1e-6);
    assert!((aligned.words[1].end - 2.0).abs() < 1e-6);
    assert!((aligned.duration - spec.duration_seconds()).abs() < 1e-6, "对齐时长与整首时长同一口径");
}

#[test]
fn the_tempo_scales_every_time() {
    let mut spec = song(&[1.0, 1.0]);
    spec.words = vec![WordSpan { text: "春风".into(), syllables: 2 }];
    let slow = spec.align().expect("valid");
    spec.tempo_bpm = 240.0;
    let fast = spec.align().expect("valid");
    assert!((slow.duration - 1.0).abs() < 1e-6);
    assert!((fast.duration - 0.5).abs() < 1e-6);
    assert!((slow.syllables[1].start - fast.syllables[1].start * 2.0).abs() < 1e-6, "变速只缩放秒数");
    assert_eq!(slow.words[0].syllables, fast.words[0].syllables, "分组不随时长改变");
}

#[test]
fn a_word_list_that_misses_a_syllable_is_rejected() {
    let mut short = song(&[1.0, 1.0, 1.0]);
    short.words = vec![WordSpan { text: "春风".into(), syllables: 2 }];
    let error = short.align().expect_err("漏掉一个音节");
    assert_eq!(error.code(), "invalid_input");
    assert!(error.to_string().contains("cover 2 syllables but the lyric has 3"), "{error}");

    let mut zero = song(&[1.0]);
    zero.words = vec![WordSpan { text: "春风".into(), syllables: 0 }, WordSpan { text: "十里".into(), syllables: 1 }];
    assert_eq!(zero.align().expect_err("零音节词").code(), "invalid_input");

    let mut blank = song(&[1.0]);
    blank.words = vec![WordSpan { text: "   ".into(), syllables: 1 }];
    assert_eq!(blank.align().expect_err("空文本").code(), "invalid_input");

    // 词表本身参与整份合同的校验，所以渲染也会被拦住。
    let mut long = song(&[1.0]);
    long.words = vec![WordSpan { text: "春风".into(), syllables: 3 }];
    assert_eq!(long.validate().expect_err("词比音节多").code(), "invalid_input");
}

#[test]
fn a_wordless_song_still_reports_its_syllables() {
    let spec = song(&[0.5, 1.5]);
    let aligned = spec.align().expect("valid");
    assert!(aligned.words.is_empty(), "没有词就只给音节时间");
    assert_eq!(aligned.syllables.len(), 2);
    assert!((aligned.syllables[0].end - 0.25).abs() < 1e-6);
    assert!((aligned.duration - 1.0).abs() < 1e-6);

    // 词表进 JSON 往返，缺省时不落字段。
    let json = serde_json::to_string(&spec).expect("json");
    assert!(!json.contains("words"), "缺省不落字段");
    let mut with_words = spec;
    with_words.words = vec![WordSpan { text: "春风".into(), syllables: 2 }];
    let json = serde_json::to_string(&with_words).expect("json");
    let read: VoiceSpec = serde_json::from_str(&json).expect("read back");
    assert_eq!(read.words, with_words.words);
}

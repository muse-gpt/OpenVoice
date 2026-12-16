//! Owner: OpenVoice. Detailed regressions for the voice bank: the table
//! contract, the timbre change without a timeline change, the delivery and the
//! out-of-range formant scale.

use media_render::write_voice;
use media_voice::{STYLES, Syllable, VoiceSpec, Vowel, render, style, style_names};

fn song() -> VoiceSpec {
    let syllables = (0..3)
        .map(|index| Syllable { onset: None, vowel: Vowel::A, coda: None, pitch: 220.0 + index as f32 * 20.0, beats: 1.0 })
        .collect();
    VoiceSpec::new(syllables)
}

fn temp_dir(name: &str) -> std::path::PathBuf {
    let mut path = std::env::temp_dir();
    path.push(format!("openvoice-style-test-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&path).expect("temp dir");
    path
}

#[test]
fn the_style_table_keeps_its_contract() {
    assert_eq!(style_names(), ["clear", "breathy", "bright", "deep", "child"]);
    for entry in STYLES {
        assert!(style(entry.name).is_some(), "{} 解析回自己", entry.name);
        assert!(!entry.description.is_empty(), "{} 有说明", entry.name);
        assert!((0.5..=2.0).contains(&entry.formant_scale), "{} 的共振峰缩放", entry.name);
        assert!((0.0..=1.0).contains(&entry.breath), "{} 的气声", entry.name);
        assert!((0.0..=10.0).contains(&entry.vibrato_rate_hz), "{} 的颤音速率", entry.name);
        assert!((0.0..=0.3).contains(&entry.vibrato_depth), "{} 的颤音深度", entry.name);
        assert!((0.0..=1.0).contains(&entry.volume), "{} 的增益", entry.name);
    }
    assert!(style("nope").is_none());
}

#[test]
fn a_style_changes_the_timbre_and_not_the_timeline() {
    let base = song();
    let reference = render(&base, 44_100.0).expect("valid");
    for entry in STYLES {
        let styled = base.clone().with_style(entry).expect("风格参数合法");
        let rendered = render(&styled, 44_100.0).expect("valid");
        assert_eq!(rendered.len(), reference.len(), "{} 不改长度", entry.name);
        assert!((styled.duration_seconds() - base.duration_seconds()).abs() < 1e-6, "{} 不改时长", entry.name);
        assert_ne!(rendered, reference, "{} 必须改音色", entry.name);
    }
}

#[test]
fn a_voice_style_reaches_the_written_delivery() {
    let dir = temp_dir("delivery");
    let plain = dir.join("plain.wav");
    let deep = dir.join("deep.wav");
    let base = song();
    let styled = base.clone().with_style(style("deep").expect("deep")).expect("valid");
    write_voice(&base, plain.to_str().expect("utf-8"), 44_100).expect("plain");
    write_voice(&styled, deep.to_str().expect("utf-8"), 44_100).expect("deep");
    let plain_bytes = std::fs::read(&plain).expect("read plain");
    let deep_bytes = std::fs::read(&deep).expect("read deep");
    assert_eq!(plain_bytes.len(), deep_bytes.len(), "音色不该改变交付长度");
    assert_ne!(plain_bytes, deep_bytes, "音色必须改变字节");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_out_of_range_formant_scale_is_rejected() {
    for scale in [0.4_f32, 2.5, f32::NAN] {
        let mut spec = song();
        spec.formant_scale = scale;
        let error = render(&spec, 44_100.0).expect_err("越界缩放");
        assert_eq!(error.code(), "invalid_input", "{scale}");
        assert!(error.to_string().contains("formant scale"), "{error}");
    }
    // 缺省值等于 1，所以不带该字段的歌逐字节不变。
    let mut explicit = song();
    explicit.formant_scale = 1.0;
    assert_eq!(render(&song(), 44_100.0).expect("valid"), render(&explicit, 44_100.0).expect("valid"));
}

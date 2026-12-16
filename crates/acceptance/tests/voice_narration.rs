//! Narration planning on the product surface: a script becomes timed segments
//! that each fit one synthesis request.
//!
//! The plan is reviewable before any engine is picked, so the assertions here are
//! about the cuts, the pauses and the accumulating timeline — not about audio.

use media_voice::*;

/// A three paragraph script with a long sentence in the middle.
fn script() -> String {
    let mut text = String::from("瑞利散射让天空变蓝。波长越短，散射越强！\n\n");
    // 超过单段预算的一句，必须在逗号处被切开。
    for _ in 0..5 {
        text.push_str("这是一句很长的解说词，用来验证切分不会改写字，");
    }
    text.push_str("这条规则对长稿尤其重要。\n\n");
    text.push_str("结论：天空的颜色来自散射。");
    text
}

/// Paragraphs and sentences are separated, and the pauses follow the cut.
#[test]
fn a_script_splits_into_paragraphs_and_sentences_with_ordered_pauses() {
    let plan = plan_narration(&script(), NarrationLimits::default()).expect("plan");
    assert!(plan.segments.len() >= 5, "三段稿被切成多段: {}", plan.segments.len());
    assert_eq!(plan.segments[0].text, "瑞利散射让天空变蓝。");
    assert_eq!(plan.segments[0].pause_ms, 260, "句末停顿");
    assert_eq!(plan.segments[1].pause_ms, 520, "第一段结束时用段末停顿");
    assert_eq!(plan.segments.last().expect("tail").pause_ms, 0, "最后一段之后不停");
    // 段落内部的切点只会更短，绝不会超过段末停顿。
    assert!(plan.segments.iter().all(|segment| segment.pause_ms <= 520));
    assert!(plan.segments.iter().any(|segment| segment.pause_ms == 120), "长句里出现句内停顿");
}

/// Every segment fits one synthesis request, so the plan is directly executable.
#[test]
fn every_segment_fits_a_single_synthesis_request() {
    let script = script();
    let plan = plan_narration(&script, NarrationLimits::default()).expect("plan");
    for segment in &plan.segments {
        assert!(segment.chars <= 120, "段落在预算内: {} 字", segment.chars);
        let chunks = split_script(&segment.text, ScriptLimits::default()).expect("chunkable");
        assert_eq!(chunks.len(), 1, "一段就是一次请求: {}", segment.text);
    }
    let joined: String = plan.segments.iter().map(|segment| segment.text.clone()).collect();
    let strip = |text: &str| text.chars().filter(|ch| !ch.is_whitespace()).count();
    assert_eq!(strip(&joined), strip(&script), "切分不改写文本");
}

/// The timeline accumulates and the totals add up.
#[test]
fn the_timeline_is_the_running_sum_of_speech_and_pauses() {
    let plan = plan_narration(&script(), NarrationLimits::default()).expect("plan");
    let mut expected = 0u64;
    for segment in &plan.segments {
        assert_eq!(segment.at_ms, expected);
        expected += segment.duration_ms + segment.pause_ms;
    }
    assert_eq!(plan.total_ms, expected);
    assert_eq!(plan.total_ms, plan.speech_ms + plan.pause_ms);
    assert_eq!(plan.chars, plan.segments.iter().map(|segment| segment.chars).sum::<usize>());
}

/// A faster pace and tighter gaps shorten the plan without moving the cuts.
#[test]
fn a_faster_pace_shortens_the_plan_without_changing_the_cuts() {
    let script = script();
    let slow = plan_narration(&script, NarrationLimits::default()).expect("slow");
    let fast = plan_narration(&script, NarrationLimits { ms_per_char: 150, ..NarrationLimits::default() }).expect("fast");
    assert_eq!(slow.segments.len(), fast.segments.len());
    assert!(fast.total_ms < slow.total_ms, "快语速更短: {} vs {}", fast.total_ms, slow.total_ms);
    assert_eq!(fast.speech_ms, fast.chars as u64 * 150);
}

/// Blank scripts and zero budgets are refused.
#[test]
fn a_blank_script_and_zero_budgets_are_refused() {
    assert_eq!(plan_narration("  \n\n ", NarrationLimits::default()).expect_err("blank").code(), "invalid_input");
    assert_eq!(
        plan_narration("甲。", NarrationLimits { max_chars: 0, ..NarrationLimits::default() }).expect_err("budget").code(),
        "invalid_input"
    );
    assert_eq!(
        plan_narration("甲。", NarrationLimits { ms_per_char: 0, ..NarrationLimits::default() }).expect_err("pace").code(),
        "invalid_input"
    );
}

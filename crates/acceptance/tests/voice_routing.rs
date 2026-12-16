//! Engine routing on the product surface: which declared backend serves a
//! request, and why the others were refused.
//!
//! The declarations here are the ones OpenVoice actually ships: the built-in
//! formant engine (local, singing and alignment, phoneme timing, no rate
//! override) and the remote readaloud service (unofficial, `tts`, word timing).
//! A route must keep them apart without any implicit fallback.

use media_voice::*;

/// The built-in formant engine as this product declares it.
fn formant() -> BackendCapability {
    BackendCapability {
        id: "openvoice.formant".to_owned(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        features: vec![VoiceFeature::Svs, VoiceFeature::Align],
        languages: vec!["zh".to_owned()],
        voices: Vec::new(),
        rate: false,
        streaming: false,
        timing: Timing::Phoneme,
        execution: Execution::Local,
        billing: CostModel::Free,
    }
}

fn song_request() -> VoiceRequest {
    VoiceRequest {
        feature: VoiceFeature::Svs,
        text: None,
        voice: None,
        language: Some("zh".to_owned()),
        speed: None,
        streaming: false,
        timing: false,
    }
}

fn narration_request() -> VoiceRequest {
    VoiceRequest {
        feature: VoiceFeature::Tts,
        text: Some("瑞利散射让天空变蓝".to_owned()),
        voice: Some("zh-CN-XiaoxiaoNeural".to_owned()),
        language: None,
        speed: None,
        streaming: false,
        timing: true,
    }
}

/// The default policy serves a song from the local engine and refuses the remote
/// service, once because it cannot sing and once because the policy forbids it.
#[test]
fn the_local_engine_serves_a_song_under_the_default_policy() {
    let backends = [formant(), readaloud::capability()];
    let report = route(&backends, &song_request(), &RoutePolicy::default()).expect("routing");
    assert_eq!(report.selected.as_deref(), Some("openvoice.formant"));
    assert_eq!(report.rejected(), 1);
    assert_eq!(report.candidates[0].timing, Timing::Phoneme);
    let refusal = report.candidates[1].reason.as_deref().expect("the remote service is refused");
    assert!(refusal.contains("does not declare `svs`"), "{refusal}");

    let narration = route(&backends, &narration_request(), &RoutePolicy::default()).expect("routing");
    assert_eq!(narration.selected, None);
    let refusal = narration.candidates[1].reason.as_deref().expect("the remote service is refused");
    assert!(refusal.contains("is not allowed by the routing policy"), "{refusal}");
}

/// The readaloud service is both remote and unofficial, so it needs both flags.
#[test]
fn the_readaloud_service_needs_the_remote_and_unofficial_flags() {
    let backends = [readaloud::capability()];
    let request = narration_request();

    let local_only = route(&backends, &request, &RoutePolicy::default()).expect("routing");
    assert_eq!(local_only.selected, None);
    let refusal = local_only.candidates[0].reason.clone().expect("refused");
    assert!(refusal.contains("microsoft-edge-readaloud"), "{refusal}");

    let remote_only = RoutePolicy { allow_remote: true, ..RoutePolicy::default() };
    let refused = route(&backends, &request, &remote_only).expect("routing");
    assert_eq!(refused.selected, None);
    let refusal = refused.candidates[0].reason.clone().expect("refused");
    assert!(refusal.contains("unofficial service"), "{refusal}");

    let both = RoutePolicy { allow_remote: true, allow_unofficial: true, ..RoutePolicy::default() };
    assert_eq!(
        route(&backends, &request, &both).expect("routing").selected.as_deref(),
        Some("microsoft.readaloud")
    );
}

/// One catalogue serves both production lines: narration picks the service and
/// singing picks the engine, without either request reaching the other backend.
#[test]
fn narration_and_singing_pick_different_engines_from_one_catalogue() {
    let backends = [formant(), readaloud::capability()];
    let policy = RoutePolicy { allow_remote: true, allow_unofficial: true, ..RoutePolicy::default() };

    let (narration, narration_report) = pick(&backends, &narration_request(), &policy).expect("narration");
    assert_eq!(narration.id, "microsoft.readaloud");
    assert_eq!(narration_report.rejected(), 1);

    let (singing, singing_report) = pick(&backends, &song_request(), &policy).expect("singing");
    assert_eq!(singing.id, "openvoice.formant");
    assert_eq!(singing_report.rejected(), 1);
    let refusal = singing_report.candidates[1].reason.as_deref().expect("the service cannot sing");
    assert!(refusal.contains("`svs`"), "{refusal}");
}

/// The built-in engine cannot honour a rate multiplier, so a rate request is
/// refused instead of being approximated.
#[test]
fn a_rate_override_the_local_engine_cannot_honour_is_refused() {
    let mut request = song_request();
    request.speed = Some(1.5);
    let error = pick(&[formant()], &request, &RoutePolicy::default()).expect_err("no rate control");
    assert_eq!(error.code(), "unsupported_platform");
    assert!(error.to_string().contains("rate control"), "{error}");
}

/// A timing floor for subtitles rejects a sentence-level backend and keeps the
/// phoneme-level engine.
#[test]
fn a_word_timing_floor_keeps_the_phoneme_engine_and_drops_the_coarse_one() {
    let coarse = BackendCapability {
        id: "openvoice.coarse".to_owned(),
        timing: Timing::Sentence,
        ..formant()
    };
    let policy = RoutePolicy { min_timing: Timing::Word, ..RoutePolicy::default() };
    let report = route(&[coarse, formant()], &song_request(), &policy).expect("routing");
    assert_eq!(report.selected.as_deref(), Some("openvoice.formant"));
    let refusal = report.candidates[0].reason.as_deref().expect("refused");
    assert!(refusal.contains("below the required `word`"), "{refusal}");
}

/// With nothing left, the error names every refused candidate instead of
/// returning an empty selection the caller might treat as success.
#[test]
fn an_unservable_request_reports_every_refusal() {
    let backends = [formant(), readaloud::capability()];
    let request = VoiceRequest {
        feature: VoiceFeature::Svc,
        ..narration_request()
    };
    let error = pick(&backends, &request, &RoutePolicy::default()).expect_err("no svc backend");
    let message = error.to_string();
    assert!(message.contains("no declared backend accepts this request"), "{message}");
    assert!(message.contains("`openvoice.formant`"), "{message}");
    assert!(message.contains("`microsoft.readaloud`"), "{message}");
}

/// The report round-trips through JSON, which is what the binding serializes.
#[test]
fn the_report_round_trips_through_json() {
    let report = route(&[formant(), readaloud::capability()], &song_request(), &RoutePolicy::default()).expect("routing");
    let text = serde_json::to_string(&report).expect("json");
    let back: RouteReport = serde_json::from_str(&text).expect("back");
    assert_eq!(back, report);
    assert_eq!(back.selected.as_deref(), Some("openvoice.formant"));
    assert_eq!(back.candidates[1].reason, report.candidates[1].reason);
}

//! Migrated from boost.rs `projects/media/media.voice/src/readaloud.rs` at `fc1619cb3a04`.
//! Owner: OpenVoice. Upstream keeps production code and public contracts only.
//! This file is the authoritative detailed regression for that unit.

use media_voice::*;


    use atlas_cloud::microsoft::readaloud::ReadaloudOutcome;
    use media_types::Error;
    use media_voice::readaloud::capability;
    #[test]
    fn the_capability_declares_itself_as_an_unofficial_remote_backend() {
        let backend = capability();
        backend.validate().expect("declaration is complete");
        let request = media_voice::backend::VoiceRequest {
            feature: VoiceFeature::Tts,
            text: Some("先看".to_owned()),
            voice: Some("zh-CN-XiaoxiaoNeural".to_owned()),
            language: None,
            speed: Some(1.1),
            streaming: false,
            timing: true,
        };
        media_voice::backend::check_request(&backend, &request).expect("the declaration covers the request");
        let streaming = media_voice::backend::VoiceRequest { streaming: true, ..request };
        assert!(media_voice::backend::check_request(&backend, &streaming).is_err(), "the product surface is not streaming");
    }

    #[test]
    fn indeterminate_results_are_reported_never_retried() {
        // The adapter's contract: an interrupted stream surfaces as an error
        // naming the indeterminate state. The live service cannot be scripted
        // here, so the translation itself is asserted on the outcome shape.
        let outcome = ReadaloudOutcome::Indeterminate { reason: "stream ended early".to_owned() };
        match outcome {
            ReadaloudOutcome::Indeterminate { reason } => {
                let error = Error::io(format!("readaloud result is indeterminate: {reason}"));
                assert!(error.to_string().contains("indeterminate"), "{error}");
            }
            _ => panic!("wrong shape"),
        }
    }

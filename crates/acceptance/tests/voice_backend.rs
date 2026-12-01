//! Migrated from boost.rs `projects/media/media.voice/src/backend.rs` at `fc1619cb3a04`.
//! Owner: OpenVoice. Upstream keeps production code and public contracts only.
//! This file is the authoritative detailed regression for that unit.

use media_voice::*;


    use media_types::{Error, digest};
    use serde::{Deserialize, Serialize};
    fn bridged() -> BackendCapability {
        BackendCapability {
            id: "openvocaloid.bridged".to_owned(),
            version: "1.0.0".to_owned(),
            features: vec![VoiceFeature::Tts],
            languages: vec!["zh-CN".to_owned(), "en-US".to_owned()],
            voices: vec!["zh-CN-Standard".to_owned()],
            rate: true,
            streaming: true,
            timing: Timing::Word,
            execution: Execution::Bridged { runtime: "engine>=1.0".to_owned() },
            billing: CostModel::Free,
        }
    }

    fn tts() -> VoiceRequest {
        VoiceRequest {
            feature: VoiceFeature::Tts,
            text: Some("瑞利散射".to_owned()),
            voice: Some("zh-CN-Standard".to_owned()),
            language: Some("zh-CN".to_owned()),
            speed: Some(1.0),
            streaming: false,
            timing: true,
        }
    }

    #[test]
    fn a_declared_request_passes() {
        check_request(&bridged(), &tts()).expect("the declaration covers the request");
    }

    #[test]
    fn an_undeclared_feature_is_refused_by_name() {
        let mut request = tts();
        request.feature = VoiceFeature::Svs;
        let error = check_request(&bridged(), &request).expect_err("svs is not declared");
        assert_eq!(error.code(), "unsupported_platform");
        assert!(error.message.contains("openvocaloid.bridged") && error.message.contains("svs"), "{}", error.message);
    }

    #[test]
    fn undeclared_language_voice_and_options_are_refused() {
        let backend = bridged();
        let mut language = tts();
        language.language = Some("ja-JP".to_owned());
        assert!(check_request(&backend, &language).expect_err("language").message.contains("ja-JP"));

        let mut voice = tts();
        voice.voice = Some("someone-else".to_owned());
        assert!(check_request(&backend, &voice).expect_err("voice").message.contains("someone-else"));

        let mut quiet = backend.clone();
        quiet.rate = false;
        assert!(check_request(&quiet, &tts()).expect_err("rate").message.contains("rate control"));

        let mut still = backend.clone();
        still.timing = Timing::None;
        assert!(check_request(&still, &tts()).expect_err("timing").message.contains("no timing"));
    }

    #[test]
    fn tts_needs_text() {
        let mut request = tts();
        request.text = Some("   ".to_owned());
        assert!(check_request(&bridged(), &request).expect_err("blank text").message.contains("needs text"));
    }

    #[test]
    fn a_bridge_without_a_runtime_is_invalid() {
        let mut backend = bridged();
        backend.execution = Execution::Bridged { runtime: String::new() };
        let error = backend.validate().expect_err("bridge needs a runtime");
        assert!(error.message.contains("without a runtime"), "{}", error.message);
    }

    #[test]
    fn the_fingerprint_covers_text_voice_and_engine_version() {
        let backend = bridged();
        let base = request_fingerprint(&backend, &tts());

        let mut other_text = tts();
        other_text.text = Some("瑞利散射与波长".to_owned());
        assert_ne!(base, request_fingerprint(&backend, &other_text));

        let mut other_voice = tts();
        other_voice.voice = Some("zh-CN-Warm".to_owned());
        assert_ne!(base, request_fingerprint(&backend, &other_voice));

        let mut upgraded = backend.clone();
        upgraded.version = "1.0.1".to_owned();
        assert_ne!(base, request_fingerprint(&upgraded, &tts()), "an engine upgrade invalidates cached audio");

        assert_eq!(base, request_fingerprint(&backend, &tts()), "the same request is stable");
    }

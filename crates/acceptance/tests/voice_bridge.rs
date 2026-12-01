//! Migrated from boost.rs `projects/media/media.voice/src/bridge.rs` at `fc1619cb3a04`.
//! Owner: OpenVoice. Upstream keeps production code and public contracts only.
//! This file is the authoritative detailed regression for that unit.

use media_voice::*;


    use media_types::Error;
    use serde::{Deserialize, Serialize};
    #[test]
    fn word_timings_come_from_the_engine_srt() {
        let srt = "1\n00:00:00,000 --> 00:00:00,320\n先看\n\n2\n00:00:00,320 --> 00:00:00,860\n请求怎么进来\n\n";
        let timings = parse_word_srt(srt).expect("timings");
        assert_eq!(timings.len(), 2);
        assert_eq!(timings[0].text, "先看");
        assert_eq!(timings[1].end_ms, 860);
        assert_eq!(timings[1].frame_range(30), [10, 26], "0.32s..0.86s at 30 fps");
    }

    #[test]
    fn a_broken_word_cue_is_an_error_instead_of_a_silent_gap() {
        let backwards = "1\n00:00:01,000 --> 00:00:00,500\nx\n\n";
        assert!(parse_word_srt(backwards).is_err());
        let bad_clock = "1\nq --> 00:00:00,500\nx\n\n";
        assert!(parse_word_srt(bad_clock).is_err());
    }

    #[test]
    fn a_failed_engine_reports_its_own_exit_instead_of_falling_back() {
        let command = BridgeCommand { program: "definitely-not-a-real-program-open-cut".to_owned(), args: Vec::new() };
        let error = run_bridge(&command).expect_err("missing program is an error");
        assert!(error.to_string().contains("cannot start"), "{error}");
    }

//! Migrated from boost.rs `projects/media/media.voice/src/tract.rs` at `fc1619cb3a04`.
//! Owner: OpenVoice. Upstream keeps production code and public contracts only.
//! This file is the authoritative detailed regression for that unit.

use media_voice::*;


    use media_voice::tract::AllPole;
    #[test]
    fn is_stable_and_resonates_at_formant() {
        let fs = 44_100.0_f32;
        let mut filter = AllPole::from_formants(&[(1000.0, 80.0)], fs);
        // 单位脉冲激励后能量有限（稳定）。
        let mut peak = 0.0_f32;
        let mut tail_energy = 0.0_f32;
        for n in 0..fs as usize {
            let y = filter.process(if n == 0 { 1.0 } else { 0.0 });
            assert!(y.is_finite());
            peak = peak.max(y.abs());
            if n > fs as usize / 2 {
                tail_energy += y * y;
            }
        }
        assert!(peak > 0.1, "impulse response too weak");
        assert!(tail_energy < peak * peak, "ringing must decay");
    }

    #[test]
    fn changing_formants_keeps_the_filter_state() {
        // 换元音不得重建滤波器：状态连续，输出在接缝处没有空档。
        let fs = 44_100.0_f32;
        let mut filter = AllPole::from_formants(&[(800.0, 90.0), (1200.0, 90.0), (2550.0, 90.0)], fs);
        let mut warm = 0.0_f32;
        for n in 0..2000 {
            let source = (2.0 * std::f32::consts::PI * 220.0 * n as f32 / fs).sin();
            warm += filter.process(source);
        }
        assert!(warm.is_finite());
        filter.set_formants(&[(300.0, 90.0), (2300.0, 90.0), (3000.0, 90.0)], fs);
        assert_eq!(filter.order(), 6, "the order is fixed for one song");
        let first = filter.process(0.0);
        assert!(first.is_finite() && first.abs() > 0.0, "state must survive the vowel change");
        let gain = filter.peak_gain(fs);
        assert!(gain > 0.0 && gain.is_finite(), "peak normalisation must stay finite");
    }

    #[test]
    fn cascade_order_is_two_per_formant() {
        let filter = AllPole::from_formants(&[(600.0, 80.0), (1200.0, 90.0), (2500.0, 120.0)], 44_100.0);
        assert_eq!(filter.order(), 6);
    }

    #[test]
    fn sinusoid_at_formant_is_amplified_vs_off_formant() {
        let fs = 44_100.0_f32;
        let measure = |freq: f32| -> f32 {
            let mut filter = AllPole::from_formants(&[(1000.0, 80.0)], fs);
            let mut max = 0.0_f32;
            for n in 0..(fs as usize) {
                let t = n as f32 / fs;
                let y = filter.process((2.0 * std::f32::consts::PI * freq * t).sin());
                if n > fs as usize / 2 {
                    max = max.max(y.abs());
                }
            }
            max
        };
        assert!(measure(1000.0) > measure(300.0), "formant must amplify");
    }

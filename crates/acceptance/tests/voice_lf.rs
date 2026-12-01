//! Migrated from boost.rs `projects/media/media.voice/src/lf.rs` at `fc1619cb3a04`.
//! Owner: OpenVoice. Upstream keeps production code and public contracts only.
//! This file is the authoritative detailed regression for that unit.

use media_voice::*;


    use media_voice::lf::{GlottalTables, PERIOD, ROWS};

    /// Reads one wavetable row through the public sampler. The row buffer is
    /// internal, so the suite samples it on the grid instead of peeking.
    fn row(tables: &GlottalTables, index: usize) -> Vec<f32> {
        let rd = 3.0 * index as f32 / (ROWS - 1) as f32;
        (0..PERIOD).map(|n| tables.sample(rd, n as f32 / PERIOD as f32)).collect()
    }

    #[test]
    fn cycle_has_long_zero_closed_phase() {
        let tables = GlottalTables::new();
        for index in 0..ROWS {
            let row = row(&tables, index);
            let zeros = row.iter().filter(|v| **v == 0.0).count();
            assert!(zeros > PERIOD / 8, "closed phase must exist");
            let energy: f32 = row.iter().map(|v| v * v).sum();
            assert!((energy - 1.0).abs() < 0.02, "unit energy, got {energy}");
            assert!(row.iter().all(|v| v.is_finite()));
        }
    }

    #[test]
    fn wavetable_is_one_contiguous_grid() {
        let tables = GlottalTables::new();
        for index in 0..ROWS {
            let row = row(&tables, index);
            assert_eq!(row.len(), PERIOD, "row {index} covers exactly one period");
            assert!(row.iter().all(|v| v.is_finite()), "row {index} is finite");
        }
        assert_eq!(tables.sample(0.0, 0.0), tables.sample(0.0, 1.0), "phase wraps at one period");
    }

    #[test]
    fn spectral_tilt_is_glottal_like() {
        // LF 源近似 −12 dB/oct：取 R_d=1.5 周期，比较 2 次与 8 次谐波能量。
        let tables = GlottalTables::new();
        let row = row(&tables, ROWS / 2);
        let magnitude = |k: usize| -> f64 {
            let (mut re, mut im) = (0.0_f64, 0.0_f64);
            for (n, x) in row.iter().enumerate() {
                let a = -2.0 * std::f64::consts::PI * k as f64 * n as f64 / PERIOD as f64;
                re += *x as f64 * a.cos();
                im += *x as f64 * a.sin();
            }
            (re * re + im * im).sqrt().max(1e-9)
        };
        let h2 = magnitude(2);
        let h8 = magnitude(8);
        let slope_db_per_oct = 20.0 * (h8 / h2).log10() / (4.0_f64).log2();
        assert!((-18.0..=-6.0).contains(&slope_db_per_oct), "tilt {slope_db_per_oct} dB/oct outside glottal range");
    }

    #[test]
    fn higher_rd_means_shorter_open_quotient() {
        // 压喉 = 高 R_d = 短开相（te = 1 − R_d/3 − t_a）。
        let tables = GlottalTables::new();
        let positive = |row: &[f32]| row.iter().filter(|v| **v > 0.0).count();
        let low = row(&tables, 4);
        let high = row(&tables, 28);
        assert!(positive(&low) > positive(&high));
    }

    #[test]
    fn interpolation_is_finite_and_reproducible() {
        let tables = GlottalTables::new();
        let a = tables.sample(1.7, 0.333);
        let b = tables.sample(1.7, 0.333);
        assert_eq!(a.to_bits(), b.to_bits());
        assert!(tables.sample(0.0, 0.0).is_finite() && tables.sample(3.0, 0.999).is_finite());
    }

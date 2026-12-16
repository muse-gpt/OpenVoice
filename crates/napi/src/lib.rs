//! Node-API surface for OpenVoice.
//!
//! Orthogonal small exports — one function per capability, library first:
//! - [`version`]: binary version for host verification.
//! - [`vowel_table`] / [`onset_table`] / [`coda_table`]: the contract's capability tables,
//!   read from the single upstream source (`media.voice`), never hand-copied.
//! - [`validate_spec`]: check a spec without rendering.
//! - [`song_info`]: derive duration/syllable count without rendering.
//! - [`render_song`]: render a spec to a WAV file.
//! - [`resolve_voice_backend`]: pick a declared backend for a request under an
//!   explicit policy, listing every refusal when none accepts it.
//! - [`convert_voice`]: convert the timbre of a take while keeping its pitch.
//!
//! This layer only maps JS values onto the upstream entries: serde
//! deserialization of [`media_voice::VoiceSpec`] and the scene-free
//! `media.render` voice export (render → PCM16 quantize → `media.codec`
//! write). Every domain rule — vowel/onset resolution, the range contract,
//! vibrato/breath bounds, the seed default and the project sample rate —
//! lives upstream; nothing here re-implements, clamps or swallows them.

#![deny(missing_docs)]

use media_types::SAMPLE_RATE;
use media_voice::{Coda, Onset, VoiceSpec, Vowel};
use wae::{CallContext, Env, Error, JsValue, Result, function, register_module};

/// Library version used by `@wae/open-voice` to verify the native binary.
#[function]
fn version(ctx: CallContext) -> Result<JsValue> {
    ctx.env().string(env!("CARGO_PKG_VERSION"))
}

/// The contracted vowels with their formant tables, in canonical order.
#[function(js_name = "vowelTable")]
fn vowel_table(ctx: CallContext) -> Result<JsValue> {
    let rows: Vec<serde_json::Value> = Vowel::ALL
        .iter()
        .map(|vowel| serde_json::json!({ "vowel": vowel.as_str(), "formants": vowel.formants() }))
        .collect();
    json_to_js(ctx.env(), &serde_json::Value::Array(rows))
}

/// The contracted onset consonant classes, in canonical order.
#[function(js_name = "onsetTable")]
fn onset_table(ctx: CallContext) -> Result<JsValue> {
    let names: Vec<serde_json::Value> = Onset::ALL
        .iter()
        .map(|onset| serde_json::Value::String(onset.as_str().to_owned()))
        .collect();
    json_to_js(ctx.env(), &serde_json::Value::Array(names))
}

/// The contracted nasal coda classes, in canonical order.
#[function(js_name = "codaTable")]
fn coda_table(ctx: CallContext) -> Result<JsValue> {
    let names: Vec<serde_json::Value> = Coda::ALL
        .iter()
        .map(|coda| serde_json::Value::String(coda.as_str().to_owned()))
        .collect();
    json_to_js(ctx.env(), &serde_json::Value::Array(names))
}

/// Validates a spec without rendering. Returns `{ ok: true }` or throws with
/// the stable `invalid_input:` prefix.
#[function(js_name = "validateSpec")]
fn validate_spec(ctx: CallContext) -> Result<JsValue> {
    let spec = read_spec(&ctx)?;
    spec.validate().map_err(map_domain_error)?;
    ctx.env().boolean(true)
}

/// Every built-in voice style, in catalogue order.
///
/// The style table lives in `media.voice::bank`; this entry only serializes it.
/// A style is a bundle of synthesis parameters (formant scale, breath, vibrato,
/// gain) — there are no samples or weights behind it.
#[function(js_name = "voiceStyles")]
fn voice_styles(ctx: CallContext) -> Result<JsValue> {
    let value = serde_json::json!(media_voice::STYLES.iter().map(style_value).collect::<Vec<_>>());
    json_to_js(ctx.env(), &value)
}

/// Resolves one voice style by name.
///
/// Argument: `{ name }`. An unknown name rejects with the stable
/// `invalid_input:` prefix, so hosts resolve the catalogue upstream instead of
/// carrying their own copy of the parameters.
#[function(js_name = "resolveVoiceStyle")]
fn resolve_voice_style(ctx: CallContext) -> Result<JsValue> {
    let arg = ctx
        .args()
        .first()
        .copied()
        .ok_or_else(|| Error::new("resolveVoiceStyle requires an options object"))?;
    let name = arg.get_named("name")?.as_string()?;
    let style = media_voice::style(&name).ok_or_else(|| {
        map_domain_error(media_types::Error::invalid_input(format!("unknown voice style: {name}")))
    })?;
    json_to_js(ctx.env(), &style_value(style))
}

/// The wire shape of one style row, shared by the list and the resolve entry.
fn style_value(style: &media_voice::VoiceStyle) -> serde_json::Value {
    serde_json::json!({
        "name": style.name,
        "description": style.description,
        "formant_scale": style.formant_scale,
        "breath": style.breath,
        "vibrato_rate_hz": style.vibrato_rate_hz,
        "vibrato_depth": style.vibrato_depth,
        "volume": style.volume,
    })
}

/// Derives duration and syllable count from a spec without rendering.
#[function(js_name = "songInfo")]
fn song_info(ctx: CallContext) -> Result<JsValue> {
    let spec = read_spec(&ctx)?;
    spec.validate().map_err(map_domain_error)?;
    let value = serde_json::json!({
        "duration_seconds": spec.duration_seconds(),
        "syllables": spec.syllables.len(),
    });
    json_to_js(ctx.env(), &value)
}

/// Aligns the declared lyric words to exact syllable times.
///
/// Argument: `{ spec }` with the same JS authoring shape as `renderSong`,
/// including optional `words: [{ text, syllables }]` that group consecutive
/// syllables into lyric words. Synthesis is syllable driven, so the start and
/// end of every syllable follow from `beats` and `tempoBpm` rather than from a
/// forced alignment estimate. A word list that does not cover the lyric
/// exactly rejects with the stable `invalid_input:` prefix instead of
/// publishing a partial alignment.
#[function(js_name = "alignSong")]
fn align_song(ctx: CallContext) -> Result<JsValue> {
    let spec = read_spec(&ctx)?;
    let aligned = spec.align().map_err(map_domain_error)?;
    let value = serde_json::json!({
        "duration_seconds": aligned.duration,
        "words": aligned.words.iter().map(|word| serde_json::json!({
            "text": word.text,
            "start": word.start,
            "end": word.end,
            "first_syllable": word.syllables.start,
            "syllables": word.syllables.len(),
        })).collect::<Vec<_>>(),
        "syllables": aligned.syllables.iter().map(|syllable| serde_json::json!({
            "index": syllable.index,
            "start": syllable.start,
            "end": syllable.end,
        })).collect::<Vec<_>>(),
    });
    json_to_js(ctx.env(), &value)
}

/// Renders a song spec into a WAV file.
///
/// Argument: `{ out: string, spec: string }` — the spec is JSON in the
/// JS authoring shape (lowercase `vowel`/`onset` names, camelCase keys,
/// `seed` defaulting to 1) and is mapped to the domain's snake_case fields
/// by this binding. An empty lyric, an unknown vowel or onset, an
/// out-of-range pitch/beats/tempo/volume/breath and non-finite values reject
/// with the stable `invalid_input:` prefix; output directory and write
/// failures keep their `io:` code. The sample rate is the project default
/// from `media.types`, passed explicitly — hosts cannot pick another rate
/// through this binding.
#[function(js_name = "renderSong")]
fn render_song(ctx: CallContext) -> Result<JsValue> {
    let spec = read_spec(&ctx)?;
    let out = ctx
        .args()
        .first()
        .copied()
        .ok_or_else(|| Error::new("renderSong requires an options object"))?
        .get_named("out")?
        .as_string()?;

    if let Some(parent) = std::path::Path::new(&out).parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| Error::new(format!("cannot create output directory: {e}")))?;
        }
    }

    // One synthesis pass feeds both the file and the meter: the host gets
    // level facts without rendering the song twice.
    let frames = media_render::voice_samples(&spec, SAMPLE_RATE).map_err(map_domain_error)?;
    media_render::write_voice_frames(&frames, &out, SAMPLE_RATE).map_err(map_domain_error)?;
    let interleaved: Vec<f32> = frames.iter().flat_map(|frame| frame.iter().copied()).collect();
    let level = media_harness::measure_f32(&interleaved);

    // The fingerprint covers the bytes on disk, so two hosts can prove they
    // produced the same asset without comparing waveforms.
    let written = std::fs::read(&out).map_err(|e| Error::new(format!("cannot read back {out}: {e}")))?;
    let bytes = written.len() as u64;
    let value = serde_json::json!({
        "out": out,
        "bytes": bytes,
        "duration_seconds": spec.duration_seconds(),
        "syllables": spec.syllables.len(),
        "fingerprint": fnv1a(&written),
        "level": {
            "peak_dbfs": level.peak_db,
            "rms_dbfs": level.rms_db,
            "clipped": level.clipped,
            "samples": level.samples,
        },
    });
    json_to_js(ctx.env(), &value)
}

/// Checks a backend declaration against a request without running anything.
///
/// Argument: `{ backend: string, request: string }`, both JSON in the JS
/// authoring shape. An undeclared feature, language, voice, rate, streaming or
/// timing request is rejected with the backend's name and an `unsupported_platform:`
/// prefix. Nothing is substituted: a caller that wants another backend has to
/// ask for it explicitly.
#[function(js_name = "checkVoiceRequest")]
fn check_voice_request(ctx: CallContext) -> Result<JsValue> {
    let (backend, request) = read_backend_request(&ctx)?;
    media_voice::check_request(&backend, &request).map_err(map_domain_error)?;
    ctx.env().boolean(true)
}

/// Fingerprint of everything that changes the produced audio.
///
/// Argument: `{ backend: string, request: string }`. The backend id and version
/// are part of the value, so upgrading the engine invalidates cached audio even
/// when the request text is unchanged.
#[function(js_name = "voiceRequestFingerprint")]
fn voice_request_fingerprint(ctx: CallContext) -> Result<JsValue> {
    let (backend, request) = read_backend_request(&ctx)?;
    let fingerprint = media_voice::request_fingerprint(&backend, &request);
    ctx.env().string(&fingerprint)
}

/// Parses the word-boundary SRT an engine reports into timings.
///
/// Argument: `{ srt: string }`. Returns `{ timings: [{ startMs, endMs, text }] }`.
/// A malformed or backwards cue is an error: a dropped word would look like a
/// successful alignment.
#[function(js_name = "parseWordTimings")]
fn parse_word_timings(ctx: CallContext) -> Result<JsValue> {
    let arg = ctx
        .args()
        .first()
        .copied()
        .ok_or_else(|| Error::new("parseWordTimings requires an options object"))?;
    let srt = arg.get_named("srt")?.as_string()?;
    let timings = media_voice::parse_word_srt(&srt).map_err(map_domain_error)?;
    let values: Vec<serde_json::Value> = timings
        .iter()
        .map(|timing| serde_json::json!({ "startMs": timing.start_ms, "endMs": timing.end_ms, "text": timing.text }))
        .collect();
    json_to_js(ctx.env(), &serde_json::json!({ "timings": values }))
}

/// The backend declaration the native readaloud client implements.
///
/// Returns the capability JSON directly: it is the declaration to pass to
/// `checkVoiceRequest` and `voiceRequestFingerprint`, so the author surface
/// never hand-writes the remote service's identity.
#[function(js_name = "readaloudCapability")]
fn readaloud_capability(ctx: CallContext) -> Result<JsValue> {
    let value = serde_json::to_value(media_voice::readaloud::capability()).map_err(|e| Error::new(format!("capability: {e}")))?;
    json_to_js(ctx.env(), &value)
}

/// Splits a long script into synthesized chunks without calling any engine.
///
/// Argument: `{ text, maxChars?, gapMs? }`. Returns `{ chunks: [{ text, chars }] }`.
/// The split follows sentence marks and then soft breaks inside an over-long
/// sentence; the text is never rewritten, so the chunks concatenate back to the
/// normalized input. Useful for previewing pagination before paying for audio.
#[function(js_name = "splitScript")]
fn split_script(ctx: CallContext) -> Result<JsValue> {
    let arg = ctx
        .args()
        .first()
        .copied()
        .ok_or_else(|| Error::new("splitScript requires an options object"))?;
    let text = arg.get_named("text")?.as_string()?;
    let limits = read_script_limits(arg)?;
    let chunks = media_voice::split_script(&text, limits).map_err(map_domain_error)?;
    let values: Vec<serde_json::Value> = chunks
        .iter()
        .map(|chunk| serde_json::json!({ "text": chunk, "chars": chunk.chars().count() }))
        .collect();
    json_to_js(ctx.env(), &serde_json::json!({ "chunks": values }))
}

/// Reads `maxChars` and `gapMs`, defaulting to the shared `ScriptLimits`.
fn read_script_limits(arg: JsValue) -> Result<media_voice::ScriptLimits> {
    let default = media_voice::ScriptLimits::default();
    Ok(media_voice::ScriptLimits {
        max_chars: script_number(arg, "maxChars")?.map_or(default.max_chars, |value| value as usize),
        gap_ms: script_number(arg, "gapMs")?.map_or(default.gap_ms, |value| value as u64),
    })
}

/// Reads an optional non-negative number.
///
/// `undefined` and `null` mean "not set"; any other non-numeric value is a
/// contract violation instead of a silently defaulted limit.
fn script_number(arg: JsValue, name: &str) -> Result<Option<f64>> {
    let value = arg.get_named(name)?;
    if value.is_undefined()? {
        return Ok(None);
    }
    match value.as_f64() {
        Ok(number) if number >= 0.0 => Ok(Some(number)),
        Ok(_) => Err(Error::new(format!("{name} must be a non-negative number"))),
        Err(_) => Ok(None),
    }
}

/// Synthesizes speech through the Edge readaloud service, in native Rust.
///
/// Argument: `{ text, voice, ratePercent?, wordBoundaries?, out, maxChars?, gapMs? }`.
/// The request goes out over the workspace WebSocket stack and the returned MP3
/// is written to `out`; word boundaries come back in absolute time inside that
/// written stream, so a decoded sample check lands on the same frame. A refused
/// token is retried once with the server's clock.
/// With `maxChars` the script is split, every chunk is synthesized with the same
/// voice and rate, and `chunks` reports each chunk's place on both clocks:
/// `assetAtMs` is the offset inside the written file (no pauses) and `atMs` is
/// the placement on the orchestration timeline (pauses included). The gap never
/// enters the audio or the timings, so it can never be added twice.
/// No Python and no external binary are involved.
#[function(js_name = "synthesizeRemote")]
fn synthesize_remote(ctx: CallContext) -> Result<JsValue> {
    let arg = ctx
        .args()
        .first()
        .copied()
        .ok_or_else(|| Error::new("synthesizeRemote requires an options object"))?;
    let text = arg.get_named("text")?.as_string()?;
    let voice = arg.get_named("voice")?.as_string()?;
    let rate = arg.get_named("ratePercent")?.as_f64().unwrap_or(0.0) as i32;
    let word_boundaries = arg.get_named("wordBoundaries")?.as_bool().unwrap_or(true);
    let out = arg.get_named("out")?.as_string()?;
    let long = script_number(arg, "maxChars")?.is_some();

    let request = media_voice::readaloud::SynthesisRequest { text, voice, rate_percent: rate, word_boundaries };
    let (mp3, timings, chunks) = if long {
        let limits = read_script_limits(arg)?;
        let synthesis = media_voice::synthesize_long(&request, limits, media_voice::readaloud::synthesize).map_err(map_domain_error)?;
        let chunks: Vec<serde_json::Value> = synthesis
            .chunks
            .iter()
            .map(|chunk| {
                serde_json::json!({
                    "text": chunk.text,
                    "atMs": chunk.at_ms,
                    "assetAtMs": chunk.asset_at_ms,
                    "durationMs": chunk.duration_ms,
                    "mp3Start": chunk.mp3_start,
                    "mp3Len": chunk.mp3_len,
                })
            })
            .collect();
        (synthesis.mp3, synthesis.timings, Some(chunks))
    }
    else {
        let synthesis = media_voice::readaloud::synthesize(&request).map_err(map_domain_error)?;
        (synthesis.mp3, synthesis.timings, None)
    };

    if let Some(parent) = std::path::Path::new(&out).parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| Error::new(format!("cannot create output directory: {e}")))?;
        }
    }
    std::fs::write(&out, &mp3).map_err(|e| Error::new(format!("cannot write {out}: {e}")))?;
    let timings: Vec<serde_json::Value> = timings
        .iter()
        .map(|timing| serde_json::json!({ "startMs": timing.start_ms, "endMs": timing.end_ms, "text": timing.text }))
        .collect();
    let mut value = serde_json::json!({ "out": out, "bytes": mp3.len(), "timings": timings });
    if let Some(chunks) = chunks {
        value["chunks"] = serde_json::Value::Array(chunks);
    }
    json_to_js(ctx.env(), &value)
}

/// Re-synthesizes one chunk of a previously split long script in place.
///
/// Argument: `{ text, voice, ratePercent?, wordBoundaries?, mp3File, index, out,
/// chunks, timings, maxChars?, gapMs? }`. `chunks` and `timings` are the JSON the
/// earlier `synthesizeRemote` returned and `mp3File` is that written stream. Only
/// the chunk at `index` is requested again; its bytes are spliced into the stream
/// and the later chunks and word boundaries shift by the measured difference, so
/// the segments before it keep their exact bytes and identity. The rewritten MP3
/// goes to `out` and the refreshed `chunks`/`timings` come back. The recorded text
/// must still match the split of `text`, otherwise nothing is consumed.
#[function(js_name = "resynthesizeChunk")]
fn resynthesize_chunk(ctx: CallContext) -> Result<JsValue> {
    let arg = ctx.args().first().copied().ok_or_else(|| Error::new("resynthesizeChunk requires an options object"))?;
    let text = arg.get_named("text")?.as_string()?;
    let voice = arg.get_named("voice")?.as_string()?;
    let rate = arg.get_named("ratePercent")?.as_f64().unwrap_or(0.0) as i32;
    let word_boundaries = arg.get_named("wordBoundaries")?.as_bool().unwrap_or(true);
    let mp3_file = arg.get_named("mp3File")?.as_string()?;
    let out = arg.get_named("out")?.as_string()?;
    let index = arg.get_named("index")?.as_f64().map_err(|_| Error::new("resynthesizeChunk needs a numeric index"))? as usize;
    let limits = read_script_limits(arg)?;
    let mp3 = std::fs::read(&mp3_file).map_err(|e| Error::new(format!("cannot read {mp3_file}: {e}")))?;
    let chunks_json = arg.get_named("chunks")?.as_string()?;
    let timings_json = arg.get_named("timings")?.as_string()?;
    let chunks: Vec<media_voice::SynthChunk> = serde_json::from_str::<Vec<serde_json::Value>>(&chunks_json)
        .map_err(|e| Error::new(format!("invalid chunks: {e}")))?
        .iter()
        .map(|value| {
            let number = |key: &str| -> Result<u64> {
                value.get(key).and_then(serde_json::Value::as_u64).ok_or_else(|| Error::new(format!("chunk member `{key}` must be an integer")))
            };
            Ok(media_voice::SynthChunk {
                text: value
                    .get("text")
                    .and_then(serde_json::Value::as_str)
                    .ok_or_else(|| Error::new("chunk needs a text"))?
                    .to_owned(),
                at_ms: number("atMs")?,
                asset_at_ms: number("assetAtMs")?,
                duration_ms: number("durationMs")? as u32,
                mp3_start: number("mp3Start")? as usize,
                mp3_len: number("mp3Len")? as usize,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let timings: Vec<media_voice::bridge::WordTiming> = serde_json::from_str::<Vec<serde_json::Value>>(&timings_json)
        .map_err(|e| Error::new(format!("invalid timings: {e}")))?
        .iter()
        .map(|value| {
            let number = |key: &str| -> Result<u64> {
                value.get(key).and_then(serde_json::Value::as_u64).ok_or_else(|| Error::new(format!("timing member `{key}` must be an integer")))
            };
            Ok(media_voice::bridge::WordTiming {
                start_ms: number("startMs")?,
                end_ms: number("endMs")?,
                text: value
                    .get("text")
                    .and_then(serde_json::Value::as_str)
                    .ok_or_else(|| Error::new("timing needs a text"))?
                    .to_owned(),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let mut synthesis = media_voice::LongSynthesis {
        chunks: chunks
            .into_iter()
            .map(|c| media_voice::SynthChunk {
                text: c.text,
                at_ms: c.at_ms,
                asset_at_ms: c.asset_at_ms,
                duration_ms: c.duration_ms,
                mp3_start: c.mp3_start,
                mp3_len: c.mp3_len,
            })
            .collect(),
        mp3,
        timings,
    };
    let request = media_voice::readaloud::SynthesisRequest { text, voice, rate_percent: rate, word_boundaries };
    media_voice::replace_chunk(&mut synthesis, &request, limits, index, media_voice::readaloud::synthesize).map_err(map_domain_error)?;
    if let Some(parent) = std::path::Path::new(&out).parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| Error::new(format!("cannot create output directory: {e}")))?;
        }
    }
    std::fs::write(&out, &synthesis.mp3).map_err(|e| Error::new(format!("cannot write {out}: {e}")))?;
    let out_timings: Vec<serde_json::Value> = synthesis
        .timings
        .iter()
        .map(|timing| serde_json::json!({ "startMs": timing.start_ms, "endMs": timing.end_ms, "text": timing.text }))
        .collect();
    let out_chunks: Vec<serde_json::Value> = synthesis
        .chunks
        .iter()
        .map(|chunk| {
            serde_json::json!({
                "text": chunk.text,
                "atMs": chunk.at_ms,
                "assetAtMs": chunk.asset_at_ms,
                "durationMs": chunk.duration_ms,
                "mp3Start": chunk.mp3_start,
                "mp3Len": chunk.mp3_len,
            })
        })
        .collect();
    let value = serde_json::json!({ "out": out, "bytes": synthesis.mp3.len(), "timings": out_timings, "chunks": out_chunks });
    json_to_js(ctx.env(), &value)
}

/// Converts the timbre of a recorded take while keeping its pitch and timing.
///
/// Argument: `{ input, out, formantScale?, breath?, smoothHz? }`. `input` is a WAV
/// file (PCM16, PCM24 or 32-bit float, mono or stereo) and the converted take is
/// written to `out` as PCM16 mono at the declared rate. The take is decoded and
/// encoded through `media.codec`, so no external tool is involved; the stereo
/// channels are summed to mono before conversion.
///
/// `formantScale` moves the spectral envelope without touching the glottal
/// period, so the pitch, note lengths and pauses stay. A scale of `1` is a
/// sample-exact identity. Out-of-range values, an empty take and an unreadable
/// WAV reject instead of being clamped.
#[function(js_name = "convertVoice")]
fn convert_voice(ctx: CallContext) -> Result<JsValue> {
    let arg = ctx
        .args()
        .first()
        .copied()
        .ok_or_else(|| Error::new("convertVoice requires an options object"))?;
    let input = arg.get_named("input")?.as_string()?;
    let out = arg.get_named("out")?.as_string()?;
    let defaults = media_voice::ConvertSpec::default();
    let spec = media_voice::ConvertSpec {
        formant_scale: arg.get_named("formantScale")?.as_f64().unwrap_or(f64::from(defaults.formant_scale)) as f32,
        breath: arg.get_named("breath")?.as_f64().unwrap_or(f64::from(defaults.breath)) as f32,
        smooth_hz: arg.get_named("smoothHz")?.as_f64().unwrap_or(f64::from(defaults.smooth_hz)) as f32,
    };

    let bytes = std::fs::read(&input).map_err(|e| Error::new(format!("io: cannot read {input}: {e}")))?;
    let (sample_rate, frames) = decode_take(&bytes).map_err(map_domain_error)?;
    let mono: Vec<f32> = frames.iter().map(|frame| 0.5 * (frame[0] + frame[1])).collect();
    let converted = media_voice::convert_take(&mono, sample_rate as f32, &spec).map_err(map_domain_error)?;

    if let Some(parent) = std::path::Path::new(&out).parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| Error::new(format!("cannot create output directory: {e}")))?;
        }
    }
    let pcm: Vec<i16> = converted.iter().map(|sample| (sample.clamp(-1.0, 1.0) * 32_767.0).round() as i16).collect();
    media_codec::write_wav(&out, &pcm, sample_rate).map_err(map_domain_error)?;

    let interleaved: Vec<f32> = converted.iter().flat_map(|sample| [*sample, *sample]).collect();
    let level = media_harness::measure_f32(&interleaved);
    let written = std::fs::read(&out).map_err(|e| Error::new(format!("cannot read back {out}: {e}")))?;
    let value = serde_json::json!({
        "out": out,
        "bytes": written.len() as u64,
        "sampleRate": sample_rate,
        "frames": converted.len(),
        "seconds": converted.len() as f64 / f64::from(sample_rate),
        "fingerprint": fnv1a(&written),
        "level": {
            "peakDbfs": level.peak_db,
            "rmsDbfs": level.rms_db,
            "clipped": level.clipped,
            "samples": level.samples,
        },
    });
    json_to_js(ctx.env(), &value)
}

/// Decodes a WAV take at its own rate, accepting the three formats the codec reads.
fn decode_take(bytes: &[u8]) -> std::result::Result<(u32, Vec<[f32; 2]>), media_types::Error> {
    if let Some(wav) = media_codec::wav::parse_wav_pcm16(bytes) {
        return Ok((wav.sample_rate, wav.frames));
    }
    if let Some(wav) = media_codec::wav::parse_wav_pcm24(bytes) {
        return Ok((wav.sample_rate, wav.frames));
    }
    if let Some(wav) = media_codec::wav::parse_wav_f32(bytes) {
        return Ok((wav.sample_rate, wav.frames));
    }
    Err(media_types::Error::invalid_input("convert input is not a readable WAV take"))
}

/// Plans a narration script into timed segments without calling any engine.
///
/// Argument: `{ text, maxChars?, msPerChar?, sentenceGapMs?, clauseGapMs?,
/// paragraphGapMs? }`. Returns `{ segments, chars, speechMs, pauseMs, totalMs }`
/// where every segment carries its text, its start, its estimated duration and
/// the pause that follows it. Blank lines split paragraphs, sentence marks split
/// sentences and an over budget sentence breaks at commas or spaces without
/// rewriting the text, so the segments concatenate back to the script.
#[function(js_name = "planNarration")]
fn plan_narration(ctx: CallContext) -> Result<JsValue> {
    let arg = ctx
        .args()
        .first()
        .copied()
        .ok_or_else(|| Error::new("planNarration requires an options object"))?;
    let text = arg.get_named("text")?.as_string()?;
    let defaults = media_voice::NarrationLimits::default();
    let number = |name: &str, fallback: u64| -> u64 {
        arg.get_named(name).ok().and_then(|value| value.as_f64().ok()).filter(|value| *value >= 0.0).map_or(fallback, |value| value as u64)
    };
    let limits = media_voice::NarrationLimits {
        max_chars: number("maxChars", defaults.max_chars as u64) as usize,
        ms_per_char: number("msPerChar", defaults.ms_per_char),
        sentence_gap_ms: number("sentenceGapMs", defaults.sentence_gap_ms),
        clause_gap_ms: number("clauseGapMs", defaults.clause_gap_ms),
        paragraph_gap_ms: number("paragraphGapMs", defaults.paragraph_gap_ms),
    };
    let plan = media_voice::plan_narration(&text, limits).map_err(map_domain_error)?;
    let value = serde_json::to_value(&plan).map_err(|e| Error::new(format!("narration: {e}")))?;
    json_to_js(ctx.env(), &value)
}

/// Routes a request to one declared backend under an explicit policy.
///
/// Argument: `{ backends: string, request: string, policy?: string }`, all JSON
/// in the JS authoring shape. Returns `{ selected, candidates }` where every
/// candidate carries its verdict and, when refused, the reason. Nothing falls
/// back: when no declaration accepts the request this rejects with the stable
/// `unsupported_platform:` prefix and lists every refusal by backend id.
#[function(js_name = "resolveVoiceBackend")]
fn resolve_voice_backend(ctx: CallContext) -> Result<JsValue> {
    let arg = ctx
        .args()
        .first()
        .copied()
        .ok_or_else(|| Error::new("resolveVoiceBackend requires an options object"))?;
    let backends = parse_backends(arg.get_named("backends")?.as_string()?)?;
    let request = parse_request(arg.get_named("request")?.as_string()?)?;
    let policy_arg = arg.get_named("policy")?;
    let policy = if policy_arg.is_undefined()? {
        media_voice::RoutePolicy::default()
    }
    else {
        parse_policy(policy_arg.as_string()?)?
    };
    let (_backend, report) = media_voice::pick(&backends, &request, &policy).map_err(map_domain_error)?;
    let value = serde_json::to_value(&report).map_err(|e| Error::new(format!("routing: {e}")))?;
    json_to_js(ctx.env(), &value)
}

/// Parses a JSON array of backend declarations with the upstream serde shapes.
fn parse_backends(json: String) -> Result<Vec<media_voice::BackendCapability>> {
    let value: serde_json::Value = serde_json::from_str(&json)
        .map_err(|e| map_domain_error(media_types::Error::invalid_input(format!("backends: {e}"))))?;
    serde_json::from_value(snake_keys(value))
        .map_err(|e| map_domain_error(media_types::Error::invalid_input(format!("backends: {e}"))))
}

/// Parses a routing policy; an unknown key is a contract violation, not a default.
fn parse_policy(json: String) -> Result<media_voice::RoutePolicy> {
    let value: serde_json::Value = serde_json::from_str(&json)
        .map_err(|e| map_domain_error(media_types::Error::invalid_input(format!("policy: {e}"))))?;
    serde_json::from_value(snake_keys(value))
        .map_err(|e| map_domain_error(media_types::Error::invalid_input(format!("policy: {e}"))))
}

/// Reads the `{ backend, request }` pair with the upstream serde shapes.
fn read_backend_request(ctx: &CallContext) -> Result<(media_voice::BackendCapability, media_voice::VoiceRequest)> {
    let arg = ctx
        .args()
        .first()
        .copied()
        .ok_or_else(|| Error::new("a backend and request JSON are required"))?;
    let backend = parse_backend(arg.get_named("backend")?.as_string()?)?;
    let request = parse_request(arg.get_named("request")?.as_string()?)?;
    Ok((backend, request))
}

fn parse_backend(json: String) -> Result<media_voice::BackendCapability> {
    let value: serde_json::Value = serde_json::from_str(&json)
        .map_err(|e| map_domain_error(media_types::Error::invalid_input(format!("backend: {e}"))))?;
    serde_json::from_value(snake_keys(value))
        .map_err(|e| map_domain_error(media_types::Error::invalid_input(format!("backend: {e}"))))
}

fn parse_request(json: String) -> Result<media_voice::VoiceRequest> {
    let value: serde_json::Value = serde_json::from_str(&json)
        .map_err(|e| map_domain_error(media_types::Error::invalid_input(format!("request: {e}"))))?;
    serde_json::from_value(snake_keys(value))
        .map_err(|e| map_domain_error(media_types::Error::invalid_input(format!("request: {e}"))))
}

/// FNV-1a 64 of the written file, in the same `016x` form as the other hashes.
fn fnv1a(bytes: &[u8]) -> String {
    let mut state = 0xcbf2_9ce4_8422_2325u64;
    for byte in bytes {
        state ^= u64::from(*byte);
        state = state.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{state:016x}")
}

/// Reads the `{ spec: string }` option object and deserializes it with the
/// upstream serde shape. The spec arrives in JS style (camelCase) and is
/// mapped to the domain's snake_case fields here — `media.voice` keeps Rust
/// native names for every other language binding. Unknown vowels/onsets and
/// malformed JSON reject explicitly; no fallback.
fn read_spec(ctx: &CallContext) -> Result<VoiceSpec> {
    let arg = ctx
        .args()
        .first()
        .copied()
        .ok_or_else(|| Error::new("a spec JSON is required"))?;
    let spec_json = arg.get_named("spec")?.as_string()?;
    let value: serde_json::Value = serde_json::from_str(&spec_json)
        .map_err(|e| map_domain_error(media_types::Error::invalid_input(format!("spec: {e}"))))?;
    serde_json::from_value::<VoiceSpec>(snake_keys(value))
        .map_err(|e| map_domain_error(media_types::Error::invalid_input(format!("spec: {e}"))))
}

/// Recursively maps JS-style camelCase keys to the domain's snake_case keys.
fn snake_keys(value: serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Object(map) => serde_json::Value::Object(
            map.into_iter().map(|(key, inner)| (camel_to_snake(&key), snake_keys(inner))).collect(),
        ),
        serde_json::Value::Array(items) => serde_json::Value::Array(items.into_iter().map(snake_keys).collect()),
        other => other,
    }
}

fn camel_to_snake(key: &str) -> String {
    let mut out = String::with_capacity(key.len() + 4);
    for letter in key.chars() {
        if letter.is_ascii_uppercase() {
            out.push('_');
            out.push(letter.to_ascii_lowercase());
        } else {
            out.push(letter);
        }
    }
    out
}

/// Maps a `media.types` domain error onto a host error, keeping the stable
/// code (`invalid_input`, `io`, …) as the message prefix so JS callers can
/// attribute failures without parsing prose.
fn map_domain_error(error: media_types::Error) -> Error {
    Error::new(format!("{}: {error}", error.code()))
}

fn json_to_js(env: Env, value: &serde_json::Value) -> Result<JsValue> {
    match value {
        serde_json::Value::Null => env.null(),
        serde_json::Value::Bool(inner) => env.boolean(*inner),
        serde_json::Value::Number(number) => {
            if let Some(integer) = number.as_i64() {
                env.int64(integer)
            } else {
                env.double(number.as_f64().unwrap_or(0.0))
            }
        }
        serde_json::Value::String(text) => env.string(text),
        serde_json::Value::Array(items) => {
            let array = env.array_with_length(items.len())?;
            for (index, item) in items.iter().enumerate() {
                array.set_element(index as u32, json_to_js(env, item)?)?;
            }
            Ok(array)
        }
        serde_json::Value::Object(map) => {
            let object = env.object()?;
            for (key, item) in map {
                object.set_named(key, json_to_js(env, item)?)?;
            }
            Ok(object)
        }
    }
}

register_module![
    version,
    vowel_table,
    onset_table,
    coda_table,
    voice_styles,
    resolve_voice_style,
    validate_spec,
    song_info,
    align_song,
    render_song,
    convert_voice,
    check_voice_request,
    resolve_voice_backend,
    voice_request_fingerprint,
    readaloud_capability,
    synthesize_remote,
    resynthesize_chunk,
    split_script,
    plan_narration,
    parse_word_timings
];

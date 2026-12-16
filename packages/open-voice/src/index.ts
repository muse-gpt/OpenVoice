/**
 * `@wae/open-voice` — vocal synthesis as a library first, CLI second.
 *
 * A song is data: syllables with an onset consonant, a vowel, a pitch and a
 * duration. The same spec and seed always render the same samples. All
 * synthesis, range validation and file encoding run in the native library
 * (the upstream `media.voice` core); this module only types and forwards.
 *
 * The exports are orthogonal small functions: inspect the contract
 * ([`listVowels`] / [`listOnsets`]), check a spec without rendering
 * ([`validateSong`] / [`songInfo`]), and render ([`renderSong`]).
 */
import { native } from './native.js';

/** The five cardinal vowels of the first contract. */
export type Vowel = 'a' | 'e' | 'i' | 'o' | 'u';

/**
 * Syllable-onset consonant classes: the audible event (fricative, plosive,
 * nasal, glide), not an IPA inventory.
 */
export type Onset = 's' | 't' | 'n' | 'r' | 'w' | 'y' | 'f';

/** Nasal coda classes that close a syllable. */
export type Coda = 'n' | 'm' | 'ng';

export interface Syllable {
    /** Onset consonant class; omit to sing the vowel alone. */
    onset?: Onset;
    /** The vowel the syllable settles on. */
    vowel: Vowel;
    /** Nasal coda; omit to end on the open vowel. */
    coda?: Coda;
    /** Fundamental frequency in Hz, 40..1200. */
    pitch: number;
    /** Duration in beats at the song tempo, 0.05..8. */
    beats: number;
}

export interface VoiceSpec {
    /** The lyric: an ordered list of syllables; at least one. */
    syllables: Syllable[];
    /** Tempo in beats per minute, 20..400. */
    tempoBpm: number;
    /** Sustained-vowel vibrato. */
    vibrato?: {
        /** Rate in Hz, 0..10. */
        rateHz: number;
        /** Depth as a fraction of the carrier, 0..0.3. */
        depth: number;
        /** Seconds before full depth, 0..2. */
        delayS: number;
    };
    /** Breath noise mixed into the voiced source, 0..1 (default 0.08). */
    breath?: number;
    /** Overall gain, 0..1 (default 0.8). */
    volume?: number;
    /**
     * Formant scale, 0.5..2 (default 1). Above one sounds smaller and
     * brighter, below one deeper and broader. It changes the timbre only,
     * never the timeline.
     */
    formantScale?: number;
    /** Random seed for the breath stream (default 1). */
    seed?: number;
    /**
     * Lyric words as groups of consecutive syllables. Omitted means no word
     * alignment, and a list that does not cover the lyric exactly is rejected
     * instead of being padded.
     */
    words?: WordSpan[];
    /**
     * Breath points that push every following syllable back. Omitted renders
     * the lyric back to back; a rest past the lyric, a non-positive length or
     * two rests at one position is rejected.
     */
    rests?: Rest[];
    /**
     * Sections that override the tempo, volume or formant scale from a
     * syllable on. Omitted keeps one setting for the whole song; a section
     * past the lyric, two sections at one index or a section that overrides
     * nothing is rejected.
     */
    sections?: VoiceSection[];
}

/** One song section: the overrides that apply from a syllable on. */
export interface VoiceSection {
    /** First syllable the section covers, 0..syllable count. */
    from: number;
    /** Tempo in beats per minute, 20..400; omitted keeps the song tempo. */
    tempoBpm?: number;
    /** Volume, 0..1; omitted keeps the song volume. */
    volume?: number;
    /** Formant scale, 0.5..2; omitted keeps the song scale. */
    formantScale?: number;
}

/** A breath point: silence before that syllable index, in beats. */
export interface Rest {
    /** Syllable index the breath precedes; the syllable count is a tail rest. */
    before: number;
    /** Silence length in beats, 0.05..16. */
    beats: number;
}

/** One lyric word: its text plus how many consecutive syllables it sings. */
export interface WordSpan {
    text: string;
    syllables: number;
}

/** One syllable's exact position in the song. */
export interface SyllableTiming {
    index: number;
    /** Start in seconds. */
    start: number;
    /** End in seconds, equal to the next syllable's start. */
    end: number;
}

/** One word's exact position plus the syllables it covers. */
export interface AlignedWord {
    text: string;
    start: number;
    end: number;
    /** Index of the first syllable the word covers. */
    firstSyllable: number;
    /** How many syllables the word covers. */
    syllables: number;
}

/**
 * Exact word and syllable times of a song.
 *
 * The numbers are derived from `beats` and `tempoBpm` rather than estimated,
 * so a subtitle or karaoke pass gets the same times the synthesiser used.
 */
export interface Alignment {
    durationSeconds: number;
    /** Empty when the spec declares no words. */
    words: AlignedWord[];
    syllables: SyllableTiming[];
}

/**
 * One named voice style: a bundle of synthesis parameters with no samples or
 * weights behind it. Applying a style only changes the timbre.
 */
export interface VoiceStyle {
    name: string;
    description: string;
    formantScale: number;
    breath: number;
    vibratoRateHz: number;
    vibratoDepth: number;
    volume: number;
}

/** One vowel with its formant centres (F1, F2, F3) in Hz. */
export interface VowelInfo {
    vowel: Vowel;
    formants: [number, number, number];
}

export interface SongInfo {
    durationSeconds: number;
    syllables: number;
}

/** Peak, RMS and clipping facts for one rendered song. */
export interface LevelStats {
    /** Peak level in dBFS. */
    peakDbfs: number;
    /** RMS level in dBFS. */
    rmsDbfs: number;
    /** Samples at or beyond full scale. */
    clipped: number;
    /** Measured samples, both channels interleaved. */
    samples: number;
}

export interface RenderedSong extends SongInfo {
    out: string;
    bytes: number;
    /** FNV-1a of the written WAV bytes; equal specs and seeds produce equal ids. */
    fingerprint: string;
    /** Measured level of the exact frames written to `out`. */
    level: LevelStats;
}

/** The contracted vowels with formant tables, in canonical order. */
export function listVowels(): VowelInfo[] {
    return native.vowelTable().map((row) => ({
        vowel: row.vowel as Vowel,
        formants: row.formants as [number, number, number],
    }));
}

/** The contracted onset consonant classes, in canonical order. */
export function listOnsets(): Onset[] {
    return native.onsetTable() as Onset[];
}

/** The contracted nasal coda classes, in canonical order. */
export function listCodas(): Coda[] {
    return native.codaTable() as Coda[];
}

/**
 * Validates a spec without rendering.
 *
 * Invalid input is rejected, never clamped: an empty lyric, an unknown vowel
 * or onset, an out-of-range pitch/beats/tempo/volume/breath or a non-finite
 * number throws with an `invalid_input:`-prefixed error.
 */
export function validateSong(spec: VoiceSpec): true {
    return native.validateSpec({ spec: JSON.stringify(spec) });
}

/** Every built-in voice style, in catalogue order. */
export function listVoiceStyles(): VoiceStyle[] {
    return native.voiceStyles().map((row) => ({
        name: row.name,
        description: row.description,
        formantScale: row.formant_scale,
        breath: row.breath,
        vibratoRateHz: row.vibrato_rate_hz,
        vibratoDepth: row.vibrato_depth,
        volume: row.volume,
    }));
}

/**
 * Applies a named voice style to a song, returning a new spec.
 *
 * Syllables, timing, seed and lyric words are preserved, so the same song
 * renders at the same length with a different timbre. An unknown style name
 * throws with an `invalid_input:`-prefixed error from the native table instead
 * of silently falling back to the unstyled voice.
 */
export function withStyle(spec: VoiceSpec, name: string): VoiceSpec {
    const style = native.resolveVoiceStyle({ name });
    return {
        ...spec,
        formantScale: style.formant_scale,
        breath: style.breath,
        volume: style.volume,
        vibrato: { rateHz: style.vibrato_rate_hz, depth: style.vibrato_depth, delayS: spec.vibrato?.delayS ?? 0.12 },
    };
}

/** Derives duration and syllable count from a spec without rendering. */
export function songInfo(spec: VoiceSpec): SongInfo {
    const info = native.songInfo({ spec: JSON.stringify(spec) });
    return { durationSeconds: info.duration_seconds, syllables: info.syllables };
}

/**
 * Aligns the lyric words to exact syllable times.
 *
 * Synthesis is syllable driven, so the times are derived from `beats` and
 * `tempoBpm` instead of being estimated. An empty lyric, a word list that does
 * not cover the lyric exactly, a zero-syllable word or an empty word text
 * throws with an `invalid_input:`-prefixed error. A spec without `words` still
 * returns every syllable time, with an empty word list.
 */
export function alignSong(spec: VoiceSpec): Alignment {
    const aligned = native.alignSong({ spec: JSON.stringify(spec) });
    return {
        durationSeconds: aligned.duration_seconds,
        words: aligned.words.map((word) => ({
            text: word.text,
            start: word.start,
            end: word.end,
            firstSyllable: word.first_syllable,
            syllables: word.syllables,
        })),
        syllables: aligned.syllables,
    };
}

/**
 * Renders a song spec into a WAV at `out`.
 *
 * Throws on invalid input exactly like [`validateSong`]; output directory and
 * write failures carry an `io:`-prefixed error.
 */
export function renderSong(spec: VoiceSpec, out: string): RenderedSong {
    const result = native.renderSong({ spec: JSON.stringify(spec), out });
    return {
        out: result.out,
        bytes: result.bytes,
        durationSeconds: result.duration_seconds,
        syllables: result.syllables,
        fingerprint: result.fingerprint,
        level: {
            peakDbfs: result.level.peak_dbfs,
            rmsDbfs: result.level.rms_dbfs,
            clipped: result.level.clipped,
            samples: result.level.samples,
        },
    };
}

/** One converted take: the written file, its frame count and its measured level. */
export interface ConvertedVoice {
    out: string;
    bytes: number;
    /** Sample rate read from the input file, stamped into the output. */
    sampleRate: number;
    /** Sample frames written, equal to the input's frame count. */
    frames: number;
    seconds: number;
    /** FNV-1a of the written WAV bytes. */
    fingerprint: string;
    level: LevelStats;
}

/**
 * Converts the timbre of a recorded take while keeping its pitch and timing.
 *
 * The take is decoded through the built-in codec, its spectral envelope is
 * warped by `formantScale` and the result is written as mono PCM16 at the rate
 * the input declared. Because the glottal period comes from the take itself,
 * notes, pauses and vibrato stay where they were — only the formants move.
 *
 * `formantScale` runs `0.5` to `2` and defaults to `1`, which reproduces the
 * take exactly. `breath` mixes in noise scaled from the take's own level, and
 * `smoothHz` is the envelope bandwidth the formants are read from (`200` to
 * `2000`, default `500`). Out-of-range values and an unreadable input throw
 * instead of being clamped.
 */
export function convertVoice(options: {
    input: string;
    out: string;
    formantScale?: number;
    breath?: number;
    smoothHz?: number;
}): ConvertedVoice {
    return native.convertVoice(options) as ConvertedVoice;
}

/** Native library version, used by hosts to verify the binary. */
export function nativeVersion(): string {
    return native.version();
}

/** A capability a voice backend may declare. */
export type VoiceFeature = 'tts' | 'svs' | 'svc' | 'align';

/** Where a backend runs. */
export type VoiceExecution =
    | { kind: 'local' }
    | { kind: 'remote'; service: string; unofficial?: boolean }
    | { kind: 'bridged'; runtime: string };

/** How a backend is paid for. */
export type VoiceCostModel = { kind: 'free' } | { kind: 'metered'; unit: string } | { kind: 'unknown' };

/** Best timing granularity a backend reports. */
export type VoiceTiming = 'none' | 'sentence' | 'word' | 'phoneme';

/**
 * What one backend declares about itself.
 *
 * A backend states its features, its languages and voices, the options it
 * honours and where it runs. Nothing is assumed: an undeclared option is
 * refused rather than approximated.
 */
export interface VoiceBackend {
    id: string;
    version: string;
    features: VoiceFeature[];
    languages?: string[];
    voices?: string[];
    /** Whether speaking rate can be set. */
    rate?: boolean;
    streaming?: boolean;
    timing?: VoiceTiming;
    execution: VoiceExecution;
    billing: VoiceCostModel;
}

/** One request against a declared backend. */
export interface VoiceRequest {
    feature: VoiceFeature;
    text?: string;
    voice?: string;
    language?: string;
    /** Speaking rate multiplier, `1` being the backend's own normal speed. */
    speed?: number;
    streaming?: boolean;
    timing?: boolean;
}

/**
 * Checks a request against a backend declaration without running anything.
 *
 * An undeclared feature, language, voice, rate, streaming or timing request
 * throws with the backend's name; nothing falls back to another backend.
 */
export function checkVoiceRequest(backend: VoiceBackend, request: VoiceRequest): true {
    return native.checkVoiceRequest({ backend: JSON.stringify(backend), request: JSON.stringify(request) });
}

/**
 * Fingerprint of everything that changes the produced audio.
 *
 * Backend id and version are included, so upgrading the engine invalidates
 * cached audio even when the request text is unchanged.
 */
export function voiceRequestFingerprint(backend: VoiceBackend, request: VoiceRequest): string {
    return native.voiceRequestFingerprint({ backend: JSON.stringify(backend), request: JSON.stringify(request) });
}

/**
 * Which execution, billing and timing options a route may pick.
 *
 * Every flag defaults to `false`: a caller that writes no policy gets the local
 * engine only. Remote, bridged, metered and unofficial backends are opt-in.
 */
export interface VoiceRoutePolicy {
    allowRemote?: boolean;
    allowBridged?: boolean;
    allowMetered?: boolean;
    allowUnofficial?: boolean;
    /** Lowest acceptable timing granularity; defaults to no requirement. */
    minTiming?: VoiceTiming;
}

/** One candidate's verdict, with the refusal reason when it was not accepted. */
export interface VoiceRouteCandidate {
    id: string;
    accepted: boolean;
    reason: string | null;
    execution: VoiceExecution;
    billing: VoiceCostModel;
    timing: VoiceTiming;
}

/** The whole routing outcome: every candidate in the order it was declared. */
export interface VoiceRouteReport {
    /** The first accepted backend id. */
    selected: string | null;
    candidates: VoiceRouteCandidate[];
}

/**
 * Picks one declared backend for a request under an explicit policy.
 *
 * Candidates are evaluated in the declared order and the first accepted one is
 * selected, so the same catalogue and policy always resolve to the same engine.
 * A refused candidate keeps its reason in the report. When nothing accepts the
 * request the call throws and lists every refusal — it never falls back to a
 * backend the caller did not allow.
 */
export function resolveVoiceBackend(
    backends: VoiceBackend[],
    request: VoiceRequest,
    policy: VoiceRoutePolicy = {},
): VoiceRouteReport {
    return native.resolveVoiceBackend({
        backends: JSON.stringify(backends),
        request: JSON.stringify(request),
        policy: JSON.stringify(policy),
    }) as VoiceRouteReport;
}

/** One word or phrase boundary measured by the engine. */
export interface WordTiming {
    startMs: number;
    endMs: number;
    text: string;
}

/**
 * Parses the word-boundary SRT the engine writes.
 *
 * A malformed or backwards cue throws: dropping a word would look like a
 * successful alignment.
 */
export function parseWordTimings(srt: string): WordTiming[] {
    return native.parseWordTimings({ srt }).timings;
}

/**
 * The backend declaration the native readaloud client implements.
 *
 * Pass it to `checkVoiceRequest` and `voiceRequestFingerprint` instead of
 * hand-writing the remote service's identity.
 */
export function readaloudCapability(): VoiceBackend {
    return native.readaloudCapability() as VoiceBackend;
}

/** One finished remote synthesis: the written file and its alignment. */
export interface RemoteSynthesis {
    out: string;
    bytes: number;
    timings: WordTiming[];
    /** Chunks in order; present only when the request declared `maxChars`. */
    chunks?: SynthChunk[];
}

/** One chunk of a long script, without any audio yet. */
export interface ScriptChunk {
    text: string;
    /** Unicode scalar count of `text`. */
    chars: number;
}

/** Chunk budget for a long script. */
export interface ScriptLimits {
    /** Maximum characters per chunk; defaults to the shared 180. */
    maxChars?: number;
    /** Pause between chunks in milliseconds; applies to the orchestration timeline only. */
    gapMs?: number;
}

/** One synthesized chunk and its place on both clocks. */
export interface SynthChunk {
    text: string;
    /** Start in milliseconds on the orchestration timeline, pauses included. */
    atMs: number;
    /** Start in milliseconds inside the written file, pauses excluded. */
    assetAtMs: number;
    /** Measured length of this chunk's own audio. */
    durationMs: number;
    /** Byte offset of this chunk's MP3 frames inside the written stream. */
    mp3Start: number;
    /** Byte length of this chunk's MP3 frames. */
    mp3Len: number;
}

/**
 * Splits a long script into synthesized chunks without calling any engine.
 *
 * Sentences break at sentence marks; an over-long sentence breaks at commas,
 * colons or spaces and only then by characters. The text is never rewritten, so
 * the chunks concatenate back to the normalized input. Empty text and a zero
 * budget throw instead of returning nothing.
 */
export function splitScript(text: string, limits: ScriptLimits = {}): ScriptChunk[] {
    return native.splitScript({ text, ...limits }).chunks;
}

/** One narration segment and its place on the plan timeline. */
export interface NarrationSegment {
    index: number;
    text: string;
    chars: number;
    /** Start in milliseconds from the top of the script. */
    atMs: number;
    /** Estimated speaking time for this segment. */
    durationMs: number;
    /** Silence after this segment; the last segment is zero. */
    pauseMs: number;
}

/** A narration script cut into timed segments, before any engine is chosen. */
export interface NarrationPlan {
    segments: NarrationSegment[];
    chars: number;
    speechMs: number;
    pauseMs: number;
    totalMs: number;
}

/** How a narration script is cut and timed. */
export interface NarrationLimits {
    /** Maximum characters per segment; defaults to the shared 120. */
    maxChars?: number;
    /** Reading time per character in milliseconds; defaults to 220. */
    msPerChar?: number;
    /** Pause after a sentence; defaults to 260. */
    sentenceGapMs?: number;
    /** Pause inside a long sentence; defaults to 120. */
    clauseGapMs?: number;
    /** Pause after a paragraph; defaults to 520. */
    paragraphGapMs?: number;
}

/**
 * Plans a narration script into timed segments without calling any engine.
 *
 * Blank lines split paragraphs, sentence marks split sentences and a sentence
 * over the character budget breaks at commas, colons or spaces. The text is
 * never rewritten, so the segments concatenate back to the script, and every
 * segment fits one synthesis request. The pause after a segment follows the
 * break that produced it, and the start time accumulates the earlier segments
 * and pauses, so `totalMs` is always `speechMs` plus `pauseMs`.
 */
export function planNarration(text: string, limits: NarrationLimits = {}): NarrationPlan {
    const plan = native.planNarration({ text, ...limits });
    return {
        segments: plan.segments.map((segment) => ({
            index: segment.index,
            text: segment.text,
            chars: segment.chars,
            atMs: segment.at_ms,
            durationMs: segment.duration_ms,
            pauseMs: segment.pause_ms,
        })),
        chars: plan.chars,
        speechMs: plan.speech_ms,
        pauseMs: plan.pause_ms,
        totalMs: plan.total_ms,
    };
}

/**
 * Synthesizes speech through the Edge readaloud service in native Rust.
 *
 * The request goes out over the workspace WebSocket stack; the MP3 is written
 * to `out` and word boundaries come back in absolute time inside that written
 * stream. A refused token is retried once with the server's clock, and a second
 * refusal fails — nothing falls back to another voice. No Python and no
 * external binary are involved on this path.
 *
 * Declaring `maxChars` splits a long script: every chunk is synthesized with
 * the same voice and rate, the stream is written as one MP3 without inserted
 * silence, and `chunks` reports each piece on both clocks — `assetAtMs` inside
 * the file and `atMs` on the orchestration timeline where the pauses live.
 */
export function synthesizeRemote(options: {
    text: string;
    voice: string;
    ratePercent?: number;
    wordBoundaries?: boolean;
    out: string;
    maxChars?: number;
    gapMs?: number;
}): RemoteSynthesis {
    return native.synthesizeRemote(options);
}

/**
 * Re-synthesizes one chunk of a previously split long script in place.
 *
 * Feed back the `chunks` and `timings` from the earlier call plus the written
 * `mp3File`; only the chunk at `index` is requested again. Its bytes are spliced
 * into the stream and the later chunks and word boundaries shift by the measured
 * difference, so the segments before it keep their exact bytes and identity and
 * the pauses are never added twice. The rewritten stream is written to `out` and
 * the refreshed `chunks`/`timings` come back. This is the local-redo path: fix one
 * sentence without re-speaking the whole script.
 */
export function resynthesizeChunk(options: {
    text: string;
    voice: string;
    ratePercent?: number;
    wordBoundaries?: boolean;
    mp3File: string;
    out: string;
    index: number;
    chunks: SynthChunk[];
    timings: WordTiming[];
    maxChars?: number;
    gapMs?: number;
}): RemoteSynthesis {
    const { chunks, timings, ...rest } = options;
    return native.resynthesizeChunk({ ...rest, chunks: JSON.stringify(chunks), timings: JSON.stringify(timings) });
}

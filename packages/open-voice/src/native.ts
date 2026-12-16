/**
 * Native binding loader for `@wae/open-voice`.
 *
 * The N-API module is the only implementation path. A missing binary produces
 * an actionable error instead of silently degrading to a JS implementation.
 */
import { createRequire } from 'node:module';
import os from 'node:os';

const require = createRequire(import.meta.url);

export type PlatformKey = 'win32-x64' | 'linux-x64' | 'linux-arm64' | 'darwin-x64' | 'darwin-arm64';

export interface NativeVowelRow {
    vowel: string;
    formants: number[];
}

export interface NativeSongInfo {
    duration_seconds: number;
    syllables: number;
}

/** Raw syllable time from the native alignment entry. */
export interface NativeSyllableTiming {
    index: number;
    start: number;
    end: number;
}

/** Raw voice-style row from the native style table. */
export interface NativeVoiceStyle {
    name: string;
    description: string;
    formant_scale: number;
    breath: number;
    vibrato_rate_hz: number;
    vibrato_depth: number;
    volume: number;
}

/** Raw word time from the native alignment entry. */
export interface NativeAlignedWord {
    text: string;
    start: number;
    end: number;
    first_syllable: number;
    syllables: number;
}

export interface NativeAlignment {
    duration_seconds: number;
    words: NativeAlignedWord[];
    syllables: NativeSyllableTiming[];
}

export interface NativeLevel {
    peak_dbfs: number;
    rms_dbfs: number;
    clipped: number;
    samples: number;
}

export interface NativeRenderResult extends NativeSongInfo {
    out: string;
    bytes: number;
    /** FNV-1a of the written WAV bytes. */
    fingerprint: string;
    level: NativeLevel;
}

export interface NativeWordTiming {
    startMs: number;
    endMs: number;
    text: string;
}

/** One converted take, as the native entry reports it. */
export interface NativeConvertedVoice {
    out: string;
    bytes: number;
    sampleRate: number;
    frames: number;
    seconds: number;
    fingerprint: string;
    level: { peakDbfs: number; rmsDbfs: number; clipped: number; samples: number };
}

/** One chunk of a split script, with its place on the whole-script timeline. */
export interface NativeSynthChunk {
    text: string;
    atMs: number;
    assetAtMs: number;
    durationMs: number;
    mp3Start: number;
    mp3Len: number;
}

/** The upstream `BackendCapability` shape, as the native side serializes it. */
export interface NativeVoiceBackend {
    id: string;
    version: string;
    features: string[];
    languages?: string[];
    voices?: string[];
    rate?: boolean;
    streaming?: boolean;
    timing?: string;
    execution: { kind: string; service?: string; runtime?: string; unofficial?: boolean };
    billing: { kind: string; unit?: string };
}

/** One evaluated candidate from the native routing entry. */
export interface NativeRouteCandidate {
    id: string;
    accepted: boolean;
    reason: string | null;
    execution: NativeVoiceBackend['execution'];
    billing: NativeVoiceBackend['billing'];
    timing: string;
}

/** The native routing report: every candidate in the caller's order. */
export interface NativeRouteReport {
    candidates: NativeRouteCandidate[];
    selected: string | null;
}

/** One narration segment, as the native planner reports it. */
export interface NativeNarrationSegment {
    index: number;
    text: string;
    chars: number;
    at_ms: number;
    duration_ms: number;
    pause_ms: number;
}

/** The native narration plan. */
export interface NativeNarrationPlan {
    segments: NativeNarrationSegment[];
    chars: number;
    speech_ms: number;
    pause_ms: number;
    total_ms: number;
}

export interface NativeBinding {
    version(): string;
    vowelTable(): NativeVowelRow[];
    onsetTable(): string[];
    codaTable(): string[];
    validateSpec(options: { spec: string }): true;
    songInfo(options: { spec: string }): NativeSongInfo;
    /** The built-in voice-style table. */
    voiceStyles(): NativeVoiceStyle[];
    /** One style row, resolved upstream; an unknown name is an error. */
    resolveVoiceStyle(options: { name: string }): NativeVoiceStyle;
    /** Exact syllable and word times of a song spec. */
    alignSong(options: { spec: string }): NativeAlignment;
    renderSong(options: { spec: string; out: string }): NativeRenderResult;
    /** Converts the timbre of a WAV take, keeping its pitch and timing. */
    convertVoice(options: { input: string; out: string; formantScale?: number; breath?: number; smoothHz?: number }): NativeConvertedVoice;
    checkVoiceRequest(options: { backend: string; request: string }): true;
    /** Picks one declared backend for a request under an explicit policy. */
    resolveVoiceBackend(options: { backends: string; request: string; policy?: string }): NativeRouteReport;
    voiceRequestFingerprint(options: { backend: string; request: string }): string;
    readaloudCapability(): NativeVoiceBackend;
    synthesizeRemote(options: {
        text: string;
        voice: string;
        ratePercent?: number;
        wordBoundaries?: boolean;
        out: string;
        /** Declaring this splits the script and synthesizes every chunk. */
        maxChars?: number;
        gapMs?: number;
    }): { out: string; bytes: number; timings: NativeWordTiming[]; chunks?: NativeSynthChunk[] };
    /** Re-synthesizes one recorded chunk in place. */
    resynthesizeChunk(options: {
        text: string;
        voice: string;
        ratePercent?: number;
        wordBoundaries?: boolean;
        mp3File: string;
        out: string;
        index: number;
        chunks: string;
        timings: string;
        maxChars?: number;
        gapMs?: number;
    }): { out: string; bytes: number; timings: NativeWordTiming[]; chunks: NativeSynthChunk[] };
    /** Splits a script without calling any engine. */
    splitScript(options: { text: string; maxChars?: number; gapMs?: number }): { chunks: Array<{ text: string; chars: number }> };
    /** Plans a narration script into timed segments without calling any engine. */
    planNarration(options: {
        text: string;
        maxChars?: number;
        msPerChar?: number;
        sentenceGapMs?: number;
        clauseGapMs?: number;
        paragraphGapMs?: number;
    }): NativeNarrationPlan;
    parseWordTimings(options: { srt: string }): { timings: NativeWordTiming[] };
}

/** Map Node platform and arch to the optionalDependency package suffix. */
export function platformKey(platform = process.platform, arch = process.arch): PlatformKey | null {
    if (platform === 'win32' && arch === 'x64') return 'win32-x64';
    if (platform === 'linux' && arch === 'x64') return 'linux-x64';
    if (platform === 'linux' && arch === 'arm64') return 'linux-arm64';
    if (platform === 'darwin' && arch === 'x64') return 'darwin-x64';
    if (platform === 'darwin' && arch === 'arm64') return 'darwin-arm64';
    return null;
}

function candidates(key: PlatformKey): string[] {
    const override = process.env.OPEN_VOICE_NATIVE;
    const scoped = `@wae/open-voice-${key}`;
    const packages = [scoped];
    return override ? [override, ...packages] : packages;
}

function load(): NativeBinding {
    const key = platformKey();
    if (!key) {
        throw new Error(
            `OpenVoice native binding is not available for ${os.platform()}-${os.arch()}.\n` +
                `Supported hosts: win32-x64, linux-x64, linux-arm64, darwin-x64, darwin-arm64.\n` +
                `Set OPEN_VOICE_NATIVE to a built .node file when staging outside the optional-dep layout.`,
        );
    }
    const errors: string[] = [];
    for (const candidate of candidates(key)) {
        try {
            return require(candidate) as NativeBinding;
        }
        catch (error) {
            errors.push(`${candidate}: ${error instanceof Error ? error.message : String(error)}`);
        }
    }
    throw new Error(
        `OpenVoice native binding is not available for ${key}.\n` +
            `Set OPEN_VOICE_NATIVE to a built .node file, or install @wae/open-voice-${key}.\n` +
            `Tried:\n${errors.map((line) => `  - ${line}`).join('\n')}`,
    );
}

export const native = load();

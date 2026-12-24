// Voice dictation for the chat box. The microphone is streamed to a live
// transcription service, so the words appear while you talk. The recording is
// kept for the first minute as well: if the live connection can't be made, it
// is transcribed in one go when you stop
// (apps/web/src/app/api/desktop/transcribe, …/live).
import { invoke } from "@tauri-apps/api/core";
import { createTranscript, type LivePart } from "@/lib/dictation-text";
import { getSessionToken } from "@/lib/kode-chat";
import { isMac } from "@/lib/platform";

const RATE = 16_000;
/** Longest recording to transcribe in one go; the server takes a little more. */
const MAX_RECORDED_MS = 60_000;
const MAX_RECORDED_SAMPLES = (RATE * (MAX_RECORDED_MS + 5_000)) / 1000;
/** Dictation stops by itself after this long, or after a silence. */
const MAX_LIVE_MS = 10 * 60_000;
const SILENCE_MS = 60_000;
/** How long to wait for the last words after stopping, */
const LAST_WORDS_MS = 6_000;
/** and once every sentence is closed and nothing more comes. */
const QUIET_MS = 1_000;

export type Dictation = {
  /** Stops the microphone and resolves with everything that was said. */
  stop: () => Promise<string>;
  /** Stops without waiting for the last words. */
  cancel: () => void;
};

export type DictationEvents = {
  onText: (text: string) => void;
  /** Loudness, 0 to 1, about ten times a second. */
  onLevel: (level: number) => void;
  /** The live connection is gone; words will come after stopping. */
  onNotLive: () => void;
  /** It has run long enough, or nothing was said for a while. */
  onLimit: () => void;
};

/** Ask for the microphone and start. Rejects when it can't be used. */
export async function startDictation(events: DictationEvents): Promise<Dictation> {
  const token = await getSessionToken();
  if (!token) throw new Error("Sign in to use dictation.");

  const recorded: Int16Array[] = [];
  let recordedSamples = 0;
  let stopped = false;
  const startedAt = Date.now();
  let heardAt = startedAt;
  let live: Live | null = null;
  let lost = false;
  const connection = openLive(token, {
    onText: (text) => {
      heardAt = Date.now();
      events.onText(text);
    },
    onLost: () => {
      lost = true;
      live = null;
      if (!stopped) events.onNotLive();
    },
  });
  if (!lost) live = connection;

  let mic: Mic;
  try {
    mic = await openMic((samples, level) => {
      if (stopped) return;
      live?.send(samples);
      if (recordedSamples < MAX_RECORDED_SAMPLES) recorded.push(samples);
      recordedSamples += samples.length;
      events.onLevel(level);
      const now = Date.now();
      const limit = live ? MAX_LIVE_MS : MAX_RECORDED_MS;
      if (now - startedAt >= limit || (live && now - heardAt >= SILENCE_MS)) events.onLimit();
    });
  } catch (error) {
    live?.close();
    throw micError(error);
  }

  return {
    stop: async () => {
      stopped = true;
      mic.close();
      const text = live ? await live.finish() : null;
      if (text !== null) return text;
      if (recordedSamples > MAX_RECORDED_SAMPLES) throw new Error("The connection dropped. What was heard so far is in the message.");
      return transcribe(token, toBase64(encodeWav(concat(recorded), RATE)));
    },
    cancel: () => {
      stopped = true;
      mic.close();
      live?.close();
    },
  };
}

type Live = {
  send: (samples: Int16Array) => void;
  /** Everything said, or null when the connection failed. */
  finish: () => Promise<string | null>;
  close: () => void;
};

type LivePass = { url: string; protocols: string[]; start: unknown };

/** Opens the live connection; audio sent before it's up is held, then sent. */
function openLive(token: string, events: { onText: (text: string) => void; onLost: () => void }): Live {
  const transcript = createTranscript();
  let waiting: Int16Array[] | null = [];
  let socket: WebSocket | null = null;
  let closed = false;
  let finishing = false;
  let settle: (text: string | null) => void = () => {};
  const finished = new Promise<string | null>((resolve) => {
    settle = resolve;
  });

  const close = () => {
    closed = true;
    waiting = null;
    socket?.close();
  };
  const lose = () => {
    if (closed) return;
    // Hearing nothing more after the last word was sent isn't a failure.
    settle(finishing && transcript.text() ? transcript.text() : null);
    close();
    events.onLost();
  };
  const done = () => {
    settle(transcript.text());
    close();
  };
  let quiet: ReturnType<typeof setTimeout> | undefined;
  const watchForQuiet = () => {
    clearTimeout(quiet);
    if (finishing && transcript.settled()) quiet = setTimeout(done, QUIET_MS);
  };
  const endAudio = () => {
    socket?.send(JSON.stringify({ type: "transcription-stream.audio-done" }));
    watchForQuiet();
  };

  void (async () => {
    try {
      const pass = await invoke<LivePass>("kontinue_api_post", { path: "/api/desktop/transcribe/live", sessionToken: token, body: {} });
      if (closed) return;
      if (!pass.url.startsWith("wss://")) throw new Error("Unexpected address");
      const connection = new WebSocket(pass.url, pass.protocols);
      socket = connection;
      connection.onopen = () => {
        connection.send(JSON.stringify(pass.start));
        for (const samples of waiting ?? []) connection.send(samples as Int16Array<ArrayBuffer>);
        waiting = null;
        if (finishing) endAudio();
      };
      connection.onmessage = (event) => {
        if (typeof event.data !== "string") return;
        const part = JSON.parse(event.data) as LivePart;
        if (part.type === "error") return lose();
        if (transcript.add(part) && !closed) events.onText(transcript.text());
        if (part.type === "finish") done();
        else watchForQuiet();
      };
      connection.onerror = lose;
      connection.onclose = lose;
    } catch {
      lose();
    }
  })();

  return {
    send: (samples) => {
      if (closed) return;
      if (waiting) waiting.push(samples);
      else if (socket?.readyState === WebSocket.OPEN) socket.send(samples as Int16Array<ArrayBuffer>);
    },
    finish: () => {
      finishing = true;
      if (!waiting && socket?.readyState === WebSocket.OPEN) endAudio();
      const timer = setTimeout(lose, LAST_WORDS_MS);
      return finished.finally(() => {
        clearTimeout(timer);
        clearTimeout(quiet);
      });
    },
    close,
  };
}

type Mic = { close: () => void };

async function openMic(onAudio: (samples: Int16Array, level: number) => void): Promise<Mic> {
  const stream = await navigator.mediaDevices.getUserMedia({
    audio: { channelCount: 1, echoCancellation: true, noiseSuppression: true },
  });
  const context = new AudioContext();
  const source = context.createMediaStreamSource(stream);
  // ScriptProcessor is deprecated but works everywhere without extra files.
  const processor = context.createScriptProcessor(4096, 1, 1);
  const resample = createResampler(context.sampleRate, RATE);
  processor.onaudioprocess = (event) => {
    const input = event.inputBuffer.getChannelData(0);
    let sum = 0;
    for (const sample of input) sum += sample * sample;
    // Speech sits around 0.02 to 0.2; spread that over the meter.
    onAudio(toPcm16(resample(input)), Math.min(1, Math.sqrt(sum / input.length) * 6));
  };
  source.connect(processor);
  processor.connect(context.destination);
  if (context.state === "suspended") void context.resume();
  return {
    close: () => {
      processor.disconnect();
      source.disconnect();
      for (const track of stream.getTracks()) track.stop();
      void context.close();
    },
  };
}

function micError(error: unknown): Error {
  const name = error instanceof DOMException ? error.name : "";
  if (name === "NotFoundError" || name === "OverconstrainedError") return new Error("No microphone found.");
  if (name === "NotReadableError") return new Error("The microphone is in use by something else.");
  return new Error(isMac
      ? "Microphone access is blocked. Allow it in System Settings, Privacy & Security, Microphone."
      : "Microphone access is blocked. Allow it for Kontinue in your computer's privacy settings.");
}

async function transcribe(token: string, audio: string): Promise<string> {
  const result = await invoke<{ text: string }>("kontinue_api_post", {
    path: "/api/desktop/transcribe",
    sessionToken: token,
    body: { audio },
  });
  return result.text;
}

/**
 * Lowers the sample rate of a stream that arrives in blocks. Blocks rarely
 * divide evenly, so what's left over goes in front of the next one.
 */
export function createResampler(from: number, to: number) {
  const ratio = from / to;
  let left = new Float32Array(0);
  let phase = 0;
  return (block: Float32Array): Float32Array => {
    if (from === to) return new Float32Array(block);
    const input = new Float32Array(left.length + block.length);
    input.set(left);
    input.set(block, left.length);
    const count = Math.max(0, Math.floor((input.length - phase) / ratio));
    const out = new Float32Array(count);
    for (let i = 0; i < count; i++) {
      // Average the samples that fall into this one.
      const start = Math.floor(phase + i * ratio);
      const end = Math.max(start + 1, Math.min(Math.floor(phase + (i + 1) * ratio), input.length));
      let sum = 0;
      for (let j = start; j < end; j++) sum += input[j] ?? 0;
      out[i] = sum / (end - start);
    }
    const used = phase + count * ratio;
    left = input.slice(Math.floor(used));
    phase = used - Math.floor(used);
    return out;
  };
}

export function toPcm16(samples: Float32Array): Int16Array {
  const out = new Int16Array(samples.length);
  for (let i = 0; i < samples.length; i++) {
    const s = Math.max(-1, Math.min(1, samples[i] ?? 0));
    out[i] = s < 0 ? s * 0x8000 : s * 0x7fff;
  }
  return out;
}

function concat(chunks: Int16Array[]): Int16Array {
  const out = new Int16Array(chunks.reduce((sum, chunk) => sum + chunk.length, 0));
  let offset = 0;
  for (const chunk of chunks) {
    out.set(chunk, offset);
    offset += chunk.length;
  }
  return out;
}

export function encodeWav(samples: Int16Array, sampleRate: number): Uint8Array {
  const buffer = new ArrayBuffer(44 + samples.length * 2);
  const view = new DataView(buffer);
  const write = (offset: number, text: string) => {
    for (let i = 0; i < text.length; i++) view.setUint8(offset + i, text.charCodeAt(i));
  };
  write(0, "RIFF");
  view.setUint32(4, 36 + samples.length * 2, true);
  write(8, "WAVE");
  write(12, "fmt ");
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true); // PCM
  view.setUint16(22, 1, true); // mono
  view.setUint32(24, sampleRate, true);
  view.setUint32(28, sampleRate * 2, true);
  view.setUint16(32, 2, true);
  view.setUint16(34, 16, true);
  write(36, "data");
  view.setUint32(40, samples.length * 2, true);
  for (let i = 0; i < samples.length; i++) view.setInt16(44 + i * 2, samples[i] ?? 0, true);
  return new Uint8Array(buffer);
}

function toBase64(bytes: Uint8Array): string {
  let binary = "";
  const step = 0x8000;
  for (let i = 0; i < bytes.length; i += step) binary += String.fromCharCode(...bytes.subarray(i, i + step));
  return btoa(binary);
}

import { describe, expect, mock, test } from "bun:test";

mock.module("@/lib/kode-chat", () => ({ getSessionToken: async () => null }));
const { createResampler, encodeWav, startDictation, toPcm16 } = await import("./dictation");

const tone = (rate: number, seconds: number, hz = 220) => Float32Array.from({ length: rate * seconds }, (_, i) => Math.sin((2 * Math.PI * hz * i) / rate) * 0.5);

describe("microphone audio", () => {
  test.each([48_000, 44_100, 16_000])("%i Hz becomes 16 kHz without gaps between blocks", (rate) => {
    const input = tone(rate, 1);
    const resample = createResampler(rate, 16_000);
    const out: number[] = [];
    for (let i = 0; i < input.length; i += 4096) out.push(...resample(input.slice(i, i + 4096)));
    expect(Math.abs(out.length - 16_000)).toBeLessThanOrEqual(1);
    // A dropped or repeated sample would show as a jump in a smooth tone.
    const jump = Math.max(...out.slice(1).map((sample, i) => Math.abs(sample - (out[i] ?? 0))));
    expect(jump).toBeLessThan(0.09);
  });

  test("loud samples are held at the limit, not wrapped round", () => {
    expect([...toPcm16(Float32Array.from([2, -2, 0]))]).toEqual([32767, -32768, 0]);
  });

  test("the recording is a valid WAV", () => {
    const wav = encodeWav(Int16Array.from([1, -1]), 16_000);
    expect(new TextDecoder().decode(wav.slice(0, 4))).toBe("RIFF");
    expect(new DataView(wav.buffer).getUint32(24, true)).toBe(16_000);
    expect(wav.length).toBe(48);
  });

  test("it asks to sign in first", async () => {
    const quiet = { onText() {}, onLevel() {}, onNotLive() {}, onLimit() {} };
    expect(startDictation(quiet)).rejects.toThrow("Sign in");
  });
});

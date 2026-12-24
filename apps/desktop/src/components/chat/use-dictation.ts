import { type RefObject, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { type Dictation, startDictation } from "@/lib/dictation";
import { follow, moveCaret, place, type Spot } from "@/lib/dictation-text";

/** One press of the button, from the first click until the last words are in. */
type Session = { dictation: Dictation | null; stopping: boolean };

export type DictationState = "idle" | "starting" | "listening" | "finishing";

/** Speech into the message box, written at the caret while you talk. */
export function useDictation({ value, setValue, field, onWritten }: {
  value: string;
  setValue: (value: string) => void;
  field: RefObject<HTMLTextAreaElement | null>;
  /** After words were written: fit the box to them. */
  onWritten: () => void;
}) {
  const [state, setState] = useState<DictationState>("idle");
  const [live, setLive] = useState(true);
  const [seconds, setSeconds] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const session = useRef<Session | null>(null);
  const spot = useRef<Spot | null>(null);
  const spoken = useRef("");
  const shown = useRef(value);
  const selection = useRef<[number, number] | null>(null);
  /** The level meter reads `--level` from here, without a render per tick. */
  const meter = useRef<HTMLButtonElement | null>(null);

  // The message changed in another way (typing, a picked file): keep the spot right.
  useLayoutEffect(() => {
    if (value !== shown.current) {
      if (spot.current) spot.current = follow(shown.current, value, spot.current, spoken.current);
      shown.current = value;
    }
    if (selection.current) {
      field.current?.setSelectionRange(...selection.current);
      selection.current = null;
    }
  }, [value, field]);

  const write = useCallback(
    (text: string) => {
      const was = spot.current;
      if (!was) return;
      spoken.current = text;
      const next = place(shown.current, was, text);
      spot.current = next.spot;
      if (next.value === shown.current) return;
      const el = field.current;
      if (el) {
        const move = (position: number) => moveCaret(position, was, next.spot, next.caret);
        selection.current = [move(el.selectionStart), move(el.selectionEnd)];
      }
      shown.current = next.value;
      setValue(next.value);
      onWritten();
    },
    [field, onWritten, setValue],
  );

  const reset = useCallback(() => {
    session.current = null;
    spot.current = null;
    spoken.current = "";
    setState("idle");
  }, []);

  const stop = useCallback(async () => {
    const mine = session.current;
    if (!mine?.dictation || mine.stopping) return;
    mine.stopping = true;
    setState("finishing");
    let problem: string | null = null;
    try {
      const text = await mine.dictation.stop();
      if (mine !== session.current) return;
      if (text) write(text);
      else problem = "Didn't hear anything. Try again closer to the microphone.";
    } catch (cause) {
      problem = message(cause);
    }
    if (mine !== session.current) return;
    setError(problem);
    reset();
  }, [reset, write]);

  const start = useCallback(async () => {
    if (session.current) return;
    const mine: Session = { dictation: null, stopping: false };
    session.current = mine;
    setError(null);
    setLive(true);
    setSeconds(0);
    setState("starting");
    const el = field.current;
    const from = el?.selectionStart ?? shown.current.length;
    spot.current = { start: from, end: el?.selectionEnd ?? from, settled: "" };
    spoken.current = "";
    try {
      const dictation = await startDictation({
        onText: (text) => mine === session.current && write(text),
        onLevel: (level) => meter.current?.style.setProperty("--level", level.toFixed(2)),
        onNotLive: () => setLive(false),
        onLimit: () => void stop(),
      });
      if (mine !== session.current) return dictation.cancel();
      mine.dictation = dictation;
      setState("listening");
      el?.focus();
    } catch (cause) {
      if (mine !== session.current) return;
      setError(message(cause));
      reset();
    }
  }, [field, reset, stop, write]);

  /** Stop at once and keep what's written (the thread changed, the box closed). */
  const cancel = useCallback(() => {
    if (!session.current) return;
    session.current.dictation?.cancel();
    reset();
  }, [reset]);

  useEffect(() => cancel, [cancel]);

  useEffect(() => {
    if (state !== "listening") return;
    const startedAt = Date.now();
    const timer = window.setInterval(() => setSeconds(Math.floor((Date.now() - startedAt) / 1000)), 500);
    return () => window.clearInterval(timer);
  }, [state]);

  const toggle = useCallback(() => {
    if (state === "idle") void start();
    else if (state === "listening") void stop();
    else if (state === "starting") cancel();
  }, [state, start, stop, cancel]);

  return { state, live, seconds, error, clearError: () => setError(null), meter, toggle, stop, cancel };
}

function message(cause: unknown): string {
  if (typeof cause === "string") return cause;
  return cause instanceof Error ? cause.message : "Couldn't transcribe that.";
}

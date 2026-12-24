// Turning a live transcript into text in the message box.
//
// The service sends the sentence being spoken again and again, corrected as it
// hears more, and closes it at a pause. The words sit in one stretch of the
// message (`Spot`) that is rewritten each time, so the rest of the message can
// still be edited while you talk.

export type LivePart =
  | { type: "transcript-delta"; id?: string; delta: string }
  | { type: "transcript-partial" | "transcript-final"; id?: string; text: string }
  | { type: "finish" }
  | { type: "error"; error?: { message?: string } }
  | { type: "stream-start" };

export function createTranscript() {
  const segments = new Map<string, { said: string; whole?: string; done?: boolean }>();
  return {
    /** Takes a part in; true when the text may have changed. */
    add(part: LivePart): boolean {
      if (part.type !== "transcript-delta" && part.type !== "transcript-partial" && part.type !== "transcript-final") return false;
      const id = part.id ?? "0";
      const segment = segments.get(id) ?? { said: "" };
      if (part.type === "transcript-delta") segment.said += part.delta;
      else if (part.type === "transcript-final" || !segment.done) segment.whole = part.text;
      if (part.type === "transcript-final") segment.done = true;
      segments.set(id, segment);
      return true;
    },
    /** True when every sentence heard so far has been closed. */
    settled(): boolean {
      return segments.size > 0 && [...segments.values()].every((segment) => segment.done);
    },
    text(): string {
      return [...segments.values()]
        .map((segment) => (segment.whole ?? segment.said).trim())
        .filter(Boolean)
        .join(" ");
    },
  };
}

/** Where the spoken words sit in the message, and what was said before the user took over. */
export type Spot = { start: number; end: number; settled: string };

const letters = (text: string) => text.toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");

/**
 * What was said after the settled part. Settled words can be re-heard a little
 * differently ("use effect" → "useEffect"), so the cut is found by letters: the
 * word boundary nearest in length, best one ending in the same letters.
 */
function unsettled(spoken: string, settled: string): string {
  const past = letters(settled);
  if (!past) return spoken;
  const words = spoken.split(/\s+/).filter(Boolean);
  const ending = past.slice(-6);
  let cut = 0;
  let best = Number.POSITIVE_INFINITY;
  let sofar = "";
  for (let i = 0; i <= words.length; i++) {
    const off = Math.abs(sofar.length - past.length) + (sofar.endsWith(ending) ? 0 : 12);
    if (off < best) {
      best = off;
      cut = i;
    }
    sofar += letters(words[i] ?? "");
  }
  return words.slice(cut).join(" ");
}

/** The message with what has been said so far written into its spot. */
export function place(value: string, spot: Spot, spoken: string): { value: string; spot: Spot; caret: number } {
  const text = unsettled(spoken, spot.settled);
  const before = value.slice(0, spot.start);
  const after = value.slice(spot.end);
  const lead = text && before && !/\s$/.test(before) ? " " : "";
  const trail = text && after && !/^\s/.test(after) ? " " : "";
  const written = lead + text + trail;
  return {
    value: before + written + after,
    spot: { ...spot, end: spot.start + written.length },
    caret: spot.start + lead.length + text.length,
  };
}

/**
 * Where the spot is after the user edits the message themselves. Editing the
 * spoken words, or typing on from them, settles them: what is said next goes
 * after, and the correction is never overwritten.
 */
export function follow(old: string, next: string, spot: Spot, spoken: string): Spot {
  if (old === next) return spot;
  const most = Math.min(old.length, next.length);
  let head = 0;
  while (head < most && old[head] === next[head]) head++;
  let tail = 0;
  while (tail < most - head && old[old.length - 1 - tail] === next[next.length - 1 - tail]) tail++;

  const moved = next.length - old.length;
  if (old.length - tail <= spot.start) return { ...spot, start: spot.start + moved, end: spot.end + moved };
  if (head > spot.end) return spot;
  const end = Math.max(spot.end + moved, next.length - tail);
  return { start: end, end, settled: spoken };
}

/** A caret or selection edge, moved along when the spot's text changes length. */
export function moveCaret(position: number, was: Spot, now: Spot, caret: number): number {
  if (position < was.start || (position === was.start && was.end > was.start)) return position;
  return position <= was.end ? caret : position + (now.end - was.end);
}

// A new line inside a list starts the next item, like in a text editor: "2. "
// after "1. …", another "- " after "- …". A new line on an empty item ends the
// list instead.

export type ListEdit = {
  /** Replace the text from here… */
  from: number;
  /** …to here… */
  to: number;
  /** …with this. */
  insert: string;
  caret: number;
};

const NUMBERED = /^([ \t]*)(\d{1,9})([.)])([ \t]+)/;
const BULLET = /^([ \t]*)([-*+•])([ \t]+)(\[[ xX]\][ \t]+)?/;

/** The items right below count on from the new one, so no number appears twice. */
function renumber(rest: string, indent: string, mark: string, last: number): string {
  const lines = rest.split("\n");
  let next = last + 1;
  // The first piece is the remainder of the line being split.
  for (let i = 1; i < lines.length; i += 1) {
    const item = lines[i].match(NUMBERED);
    if (item && item[1] === indent && item[3] === mark) {
      lines[i] = `${indent}${next}${mark}${item[4]}${lines[i].slice(item[0].length)}`;
      next += 1;
      // Lines indented under an item belong to it; anything else ends the list.
    } else if (!lines[i].startsWith(`${indent} `) && !lines[i].startsWith(`${indent}\t`)) break;
  }
  return lines.join("\n");
}

/** What a new line at the caret should do, or null for a plain one. */
export function continueList(text: string, start: number, end: number): ListEdit | null {
  const lineStart = text.lastIndexOf("\n", start - 1) + 1;
  const line = text.slice(lineStart, start);
  const number = line.match(NUMBERED);
  const bullet = number ? null : line.match(BULLET);
  const marker = number ?? bullet;
  if (!marker) return null;
  const lineEnd = text.indexOf("\n", end);
  const after = text.slice(end, lineEnd < 0 ? text.length : lineEnd);
  if (start === end && !line.slice(marker[0].length).trim() && !after.trim()) {
    return { from: lineStart, to: start + after.length, insert: "", caret: lineStart };
  }
  if (bullet) {
    const insert = `\n${bullet[1]}${bullet[2]}${bullet[3]}${bullet[4] ? "[ ] " : ""}`;
    return { from: start, to: end, insert, caret: start + insert.length };
  }
  if (!number) return null;
  const [, indent, digits, mark, space] = number;
  const next = Number(digits) + 1;
  const insert = `\n${indent}${next}${mark}${space}`;
  const rest = text.slice(end);
  const counted = renumber(rest, indent, mark, next);
  // Only as far as something changed, so an undo gives back just that.
  let tail = rest.length;
  let countedTail = counted.length;
  while (tail > 0 && countedTail > 0 && rest[tail - 1] === counted[countedTail - 1]) {
    tail -= 1;
    countedTail -= 1;
  }
  return { from: start, to: end + tail, insert: insert + counted.slice(0, countedTail), caret: start + insert.length };
}

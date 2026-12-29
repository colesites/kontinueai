// Web addresses inside plain text.

export type TextPart = { text: string; /** Where it leads, when it is an address. */ url?: string };

const ADDRESS = /\b(?:https?:\/\/|www\.)[^\s<>"'`]+/gi;

/** "(see https://a.com/b)." → the address without the closing marks around it. */
function trimmed(address: string): string {
  let end = address.length;
  for (; end > 0; end -= 1) {
    const last = address[end - 1];
    if (/[.,;:!?*_~]/.test(last)) continue;
    const open = last === ")" ? "(" : last === "]" ? "[" : last === "}" ? "{" : null;
    if (!open) break;
    const body = address.slice(0, end);
    // A bracket that was opened inside the address is part of it.
    if (body.split(open).length >= body.split(last).length) break;
  }
  return address.slice(0, end);
}

export function splitLinks(text: string): TextPart[] {
  const parts: TextPart[] = [];
  let at = 0;
  for (const match of text.matchAll(ADDRESS)) {
    const address = trimmed(match[0]);
    if (!/^(?:https?:\/\/|www\.)[^.\s/]/i.test(address)) continue;
    if (match.index > at) parts.push({ text: text.slice(at, match.index) });
    parts.push({ text: address, url: /^www\./i.test(address) ? `https://${address}` : address });
    at = match.index + address.length;
  }
  if (at < text.length) parts.push({ text: text.slice(at) });
  return parts;
}

/** The address at this position in the text, if there is one. */
export function linkAt(text: string, position: number): string | null {
  let at = 0;
  for (const part of splitLinks(text)) {
    if (part.url && position >= at && position <= at + part.text.length) return part.url;
    at += part.text.length;
  }
  return null;
}

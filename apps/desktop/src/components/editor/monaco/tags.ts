// Tag pairs in HTML-like files, found with a small scanner: which tag a `>`
// just opened, and where an opening tag's partner is. JSX uses TypeScript.

export type TagName = { start: number; end: number; name: string };
type Tag = TagName & { kind: "open" | "close" | "self"; tagEnd: number };
export type TagPair = { open: TagName; close: TagName | null };

const VOID = new Set("area base br col embed hr img input link meta param source track wbr".split(" "));
/** Their text isn't markup. (In .vue/.svelte the template itself still is.) */
const RAW = new Set(["script", "style", "textarea", "title"]);
const NAME = /[A-Za-z][\w.:-]*/y;

/** Every tag, in order. `xml` keeps letter case and has no void or raw tags. */
export function scanTags(text: string, xml = false): Tag[] {
  const tags: Tag[] = [];
  let i = 0;
  while (i < text.length) {
    const lt = text.indexOf("<", i);
    if (lt === -1) break;
    if (text.startsWith("<!--", lt)) {
      const end = text.indexOf("-->", lt + 4);
      i = end === -1 ? text.length : end + 3;
      continue;
    }
    if (text.startsWith("<![CDATA[", lt)) {
      const end = text.indexOf("]]>", lt);
      i = end === -1 ? text.length : end + 3;
      continue;
    }
    const closing = text[lt + 1] === "/";
    NAME.lastIndex = lt + (closing ? 2 : 1);
    const match = NAME.exec(text);
    if (!match) {
      i = lt + 1;
      continue;
    }
    const start = lt + (closing ? 2 : 1);
    const end = start + match[0].length;
    const tagEnd = tagEndFrom(text, end);
    if (tagEnd === -1) {
      // Still being typed; the next `<` starts something else.
      i = end;
      continue;
    }
    const name = match[0];
    const self = text[tagEnd - 1] === "/" || (!xml && VOID.has(name.toLowerCase()));
    tags.push({ start, end, name, kind: closing ? "close" : self ? "self" : "open", tagEnd });
    i = tagEnd + 1;
    if (!xml && !closing && !self && RAW.has(name.toLowerCase())) {
      const close = text.slice(i).search(new RegExp(`</${name}\\b`, "i"));
      i = close === -1 ? text.length : i + close;
    }
  }
  return tags;
}

/** Index of the `>` ending a tag, skipping quotes and `{…}` values. */
function tagEndFrom(text: string, from: number): number {
  let quote = "";
  let depth = 0;
  for (let i = from; i < text.length; i++) {
    const c = text[i];
    if (quote) {
      if (c === quote) quote = "";
    } else if (c === '"' || c === "'" || c === "`") quote = c;
    else if (c === "{") depth++;
    else if (c === "}") depth = Math.max(0, depth - 1);
    else if (depth === 0 && c === ">") return i;
    else if (depth === 0 && c === "<") return -1;
  }
  return -1;
}

export function pairTags(text: string, xml = false): TagPair[] {
  const same = (a: string, b: string) => (xml ? a === b : a.toLowerCase() === b.toLowerCase());
  const pairs: TagPair[] = [];
  const stack: TagPair[] = [];
  for (const tag of scanTags(text, xml)) {
    if (tag.kind === "open") {
      const pair: TagPair = { open: tag, close: null };
      pairs.push(pair);
      stack.push(pair);
    } else if (tag.kind === "close") {
      // Unclosed tags in between (<li>, <p>) end here too.
      const at = stack.findLastIndex((pair) => same(pair.open.name, tag.name));
      if (at === -1) continue;
      stack[at].close = tag;
      stack.length = at;
    }
  }
  return pairs;
}

/** What to insert after typing the `>` just before `offset`, or null. */
export function closingTagAfter(text: string, offset: number, xml = false): string | null {
  if (text[offset - 1] !== ">") return null;
  const tag = scanTags(text, xml).find((each) => each.tagEnd === offset - 1);
  if (tag?.kind !== "open") return null;
  const pair = pairTags(text, xml).find((each) => each.open.start === tag.start);
  return pair && !pair.close ? `</${tag.name}>` : null;
}

/** What completes `</` typed just before `offset`: the nearest open tag. */
export function closingTagName(text: string, offset: number, xml = false): string | null {
  if (text.slice(offset - 2, offset) !== "</") return null;
  const open = pairTags(text.slice(0, offset - 2), xml).filter((pair) => !pair.close);
  const last = open[open.length - 1];
  return last ? `${last.open.name}>` : null;
}

/** Both names of the pair whose name `offset` is in. */
export function linkedNames(text: string, offset: number, xml = false): [TagName, TagName] | null {
  for (const { open, close } of pairTags(text, xml)) {
    if (!close) continue;
    if ((offset >= open.start && offset <= open.end) || (offset >= close.start && offset <= close.end)) return [open, close];
  }
  return null;
}

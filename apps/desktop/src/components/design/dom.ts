// Reading and changing the elements of a screen. An element is named by its
// path: child positions from the screen's body, so a selection survives the
// screen being drawn again.

export type Selection = { screen: string; path: number[] | null } | null;

export type Rect = { x: number; y: number; width: number; height: number };

const SKIP = new Set(["STYLE", "SCRIPT", "TITLE", "META", "LINK"]);

export const isElement = (node: Node | null | undefined): node is HTMLElement => !!node && node.nodeType === 1;
export const isLayer = (node: Element) => !SKIP.has(node.tagName.toUpperCase());
export const layersOf = (element: Element): HTMLElement[] => [...element.children].filter(isLayer) as HTMLElement[];

export function pathOf(element: Element): number[] {
  const path: number[] = [];
  for (let node: Element | null = element; node && node.tagName !== "BODY"; node = node.parentElement) {
    if (!node.parentElement) return [];
    path.unshift([...node.parentElement.children].indexOf(node));
  }
  return path;
}

export function elementAt(body: Element | null | undefined, path: number[] | null | undefined): HTMLElement | null {
  if (!body || !path?.length) return null;
  let node: Element | undefined = body;
  for (const index of path) node = node?.children[index];
  return (node as HTMLElement | undefined) ?? null;
}

export const samePath = (a: number[] | null | undefined, b: number[] | null | undefined) => (a ?? []).join() === (b ?? []).join();

/** The screen's own container: its single top element, else the body. */
export function rootOf(body: Element): HTMLElement {
  const layers = layersOf(body);
  return layers.length === 1 ? layers[0] : (body as HTMLElement);
}

export function serialize(body: Element): string {
  const copy = body.cloneNode(true) as Element;
  for (const node of copy.querySelectorAll("[contenteditable]")) {
    node.removeAttribute("contenteditable");
    node.removeAttribute("spellcheck");
  }
  for (const node of copy.querySelectorAll('[style=""]')) node.removeAttribute("style");
  return copy.innerHTML.trim();
}

/** True when an element holds text and nothing that has to stay an element. */
export function isText(element: Element): boolean {
  if (/^(svg|path|img|input|textarea|select|video|canvas)$/i.test(element.tagName)) return false;
  return !!element.textContent?.trim() && [...element.children].every((child) => /^(b|strong|i|em|span|a|br|small|code|sup|sub|u|mark)$/i.test(child.tagName) && child.children.length === 0 && !child.className);
}

const NAMES: Record<string, string> = { a: "Link", button: "Button", img: "Image", input: "Field", textarea: "Field", select: "Select", svg: "Icon", header: "Header", footer: "Footer", nav: "Navigation", main: "Main", aside: "Aside", section: "Section", article: "Article", ul: "List", ol: "List", li: "Item", form: "Form", label: "Label", table: "Table", hr: "Line", h1: "Heading", h2: "Heading", h3: "Heading", h4: "Heading", p: "Text" };

export function layerName(element: Element): string {
  const own = element.getAttribute("data-name") ?? element.getAttribute("aria-label");
  if (own) return own;
  if (isText(element)) return element.textContent!.replace(/\s+/g, " ").trim().slice(0, 48);
  const name = element.getAttribute("class")?.split(/\s+/)[0]?.replace(/[-_]+/g, " ");
  if (name) return name[0].toUpperCase() + name.slice(1);
  return NAMES[element.tagName.toLowerCase()] ?? (element.children.length ? "Frame" : "Rectangle");
}

/** What a click selects: like Figma, the outer layer first, and a sibling of
 *  the selected layer when there is one. `deep` picks what is under it. */
export function pick(hit: Element | null, body: Element, selected: HTMLElement | null, deep: boolean): HTMLElement | null {
  if (!hit) return null;
  const root = rootOf(body);
  // Parts of an icon are not layers of their own.
  const target = (hit.closest("svg") ?? hit) as HTMLElement;
  if (target === body || target === root || !root.contains(target)) return null;
  if (deep) return target;
  const scope = selected && root.contains(selected) && selected !== root ? selected.parentElement! : root;
  for (let within: HTMLElement = scope; ; within = within.parentElement!) {
    if (within.contains(target) && within !== target) {
      let node = target;
      while (node.parentElement && node.parentElement !== within) node = node.parentElement;
      return node;
    }
    if (within === root || !within.parentElement) return null;
  }
}

/** One level further in, towards what was double-clicked. */
export function pickInside(hit: Element | null, selected: HTMLElement): HTMLElement | null {
  const target = (hit?.closest("svg") ?? hit) as HTMLElement | null;
  if (!target || target === selected || !selected.contains(target)) return null;
  let node = target;
  while (node.parentElement && node.parentElement !== selected) node = node.parentElement;
  return node;
}

export const isRow = (element: HTMLElement) => {
  const style = element.ownerDocument.defaultView!.getComputedStyle(element);
  if (style.display.includes("grid")) return style.gridTemplateColumns.split(" ").length > 1;
  return style.display.includes("flex") && style.flexDirection.startsWith("row");
};

export const isFree = (element: HTMLElement) => {
  const { position } = element.ownerDocument.defaultView!.getComputedStyle(element);
  return position === "absolute" || position === "fixed";
};

/** Where something dropped at a point in the screen lands: which container,
 *  before which child, and the line that shows it. */
export function dropAt(document: Document, x: number, y: number, moving: Element | null): { parent: HTMLElement; before: HTMLElement | null; line: Rect } | null {
  let parent = document.elementFromPoint(x, y) as HTMLElement | null;
  if (!parent) return null;
  const root = rootOf(document.body);
  while (parent && (moving?.contains(parent) || parent.closest("svg") || isText(parent) || /^(input|textarea|select|img|hr|button)$/i.test(parent.tagName))) parent = parent.parentElement;
  if (!parent || !document.body.contains(parent) || parent === document.body) parent = root;
  const row = isRow(parent);
  const children = layersOf(parent).filter((child) => child !== moving && !isFree(child));
  const before = children.find((child) => {
    const box = child.getBoundingClientRect();
    return row ? (y < box.top || (y <= box.bottom && x < box.left + box.width / 2)) : y < box.top + box.height / 2;
  }) ?? null;
  const area = parent.getBoundingClientRect();
  const last = children.at(-1)?.getBoundingClientRect();
  const next = before?.getBoundingClientRect();
  const line: Rect = row
    ? { x: next ? next.left - 2 : last ? last.right + 2 : area.left + 4, y: (next ?? last ?? area).top, width: 0, height: (next ?? last ?? area).height }
    : { x: (next ?? last ?? area).left, y: next ? next.top - 2 : last ? last.bottom + 2 : area.top + 4, width: (next ?? last ?? area).width, height: 0 };
  return { parent, before, line };
}

/** "#1a1a1a" from a computed "rgb(26, 26, 26)"; keeps alpha as 8 digits. */
export function toHex(color: string): string | null {
  const match = /rgba?\(([^)]+)\)/.exec(color);
  if (!match) return /^#[0-9a-f]{3,8}$/i.test(color) ? color : null;
  const [r, g, b, a = 1] = match[1].split(/[\s,/]+/).filter(Boolean).map(Number);
  if (a === 0) return null;
  const hex = (value: number) => Math.round(value).toString(16).padStart(2, "0");
  return `#${hex(r)}${hex(g)}${hex(b)}${a < 1 ? hex(a * 255) : ""}`;
}

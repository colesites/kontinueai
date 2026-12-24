// Design: screens an agent draws as HTML and CSS, edited on a canvas by chat or
// by hand, then handed to a coding agent as exact files.
//
// A screen is one HTML fragment (a <style> and its markup). That is what the
// canvas shows, what hand edits change, and what the coding agent reads, so
// nothing is lost in between.

import { useSyncExternalStore } from "react";
import { writeFile } from "@/components/panel/panel-api";

export type Screen = { id: string; name: string; x: number; y: number; width: number; height: number; html: string };

export type DesignMessage = { id: string; role: "user" | "assistant"; text: string; at: number };

export type Design = {
  id: string;
  name: string;
  /** The project it is for; agents read its styles and get its files. */
  projectPath: string | null;
  screens: Screen[];
  messages: DesignMessage[];
  createdAt: number;
  updatedAt: number;
};

export const SIZES = [
  { label: "Phone", width: 390, height: 844 },
  { label: "Tablet", width: 834, height: 1112 },
  { label: "Desktop", width: 1440, height: 900 },
] as const;

/** Space between screens on the canvas. */
export const GAP = 96;

// ---------------------------------------------------------------------------
// Store: IndexedDB, because screens outgrow localStorage's few megabytes
// ---------------------------------------------------------------------------

const DB = "kontinue-designs";
const STORE = "designs";
let designs: Design[] = [];
let loaded = false;
const listeners = new Set<() => void>();
const emit = () => {
  for (const listener of listeners) listener();
};

let database: Promise<IDBDatabase> | null = null;
function open(): Promise<IDBDatabase> {
  database ??= new Promise((resolve, reject) => {
    const request = indexedDB.open(DB, 1);
    request.onupgradeneeded = () => request.result.createObjectStore(STORE, { keyPath: "id" });
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
  return database;
}

async function load() {
  if (loaded || typeof indexedDB === "undefined") return;
  loaded = true;
  try {
    const db = await open();
    const saved = await new Promise<Design[]>((resolve, reject) => {
      const request = db.transaction(STORE).objectStore(STORE).getAll();
      request.onsuccess = () => resolve(request.result as Design[]);
      request.onerror = () => reject(request.error);
    });
    const known = new Set(designs.map((design) => design.id));
    designs = [...designs, ...saved.filter((design) => !known.has(design.id))].sort((a, b) => b.updatedAt - a.updatedAt);
    emit();
  } catch (error) {
    console.warn("[kode] designs could not be read", error);
  }
}

// Dragging changes a design many times a second; it is written once it settles.
const pending = new Map<string, number>();
function persist(id: string) {
  window.clearTimeout(pending.get(id));
  pending.set(
    id,
    window.setTimeout(() => {
      pending.delete(id);
      const design = designs.find((item) => item.id === id);
      void open()
        .then((db) => {
          const store = db.transaction(STORE, "readwrite").objectStore(STORE);
          if (design) store.put(design);
          else store.delete(id);
        })
        .catch((error) => console.warn("[kode] design not saved", error));
    }, 300),
  );
}

export function useDesigns(): Design[] {
  void load();
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    () => designs,
  );
}

export const getDesign = (id: string) => designs.find((design) => design.id === id);

export function createDesign(name: string, projectPath: string | null): Design {
  const now = Date.now();
  const design: Design = { id: crypto.randomUUID(), name, projectPath, screens: [], messages: [], createdAt: now, updatedAt: now };
  designs = [design, ...designs];
  emit();
  persist(design.id);
  return design;
}

export function updateDesign(id: string, change: Partial<Design> | ((design: Design) => Partial<Design>)) {
  designs = designs.map((design) =>
    design.id === id ? { ...design, ...(typeof change === "function" ? change(design) : change), updatedAt: Date.now() } : design,
  );
  emit();
  persist(id);
}

export function removeDesign(id: string) {
  designs = designs.filter((design) => design.id !== id);
  emit();
  persist(id);
}

/** Where the next screen goes: to the right of the others, tops level. */
export function nextSpot(screens: Screen[]): { x: number; y: number } {
  if (screens.length === 0) return { x: 0, y: 0 };
  return { x: Math.max(...screens.map((screen) => screen.x + screen.width)) + GAP, y: Math.min(...screens.map((screen) => screen.y)) };
}

// ---------------------------------------------------------------------------
// Talking to the agent
// ---------------------------------------------------------------------------

export const DESIGN_SYSTEM = `You are a senior product designer working in Kontinue's Design canvas. You draw real screens as HTML and CSS. The user sees them on a canvas and edits them by hand, and a coding agent later builds from your exact markup.

Reply with one or two plain sentences on what you made or changed, then the screens:

<screen name="Sign in" width="390" height="844">
<style>…</style>
<main class="page">…</main>
</screen>

Rules for screens
- To change a screen that exists, return it whole with the same name. Return only the screens that change. Use a new name for a new screen.
- Phone screens are 390 by 844, tablet 834 by 1112, desktop 1440 by 900, unless the user asks for another size. Taller is fine when the content scrolls.
- Plain HTML and CSS only: no scripts, no external stylesheets, no frameworks, no comments. Put CSS in one <style> with short class names. Declare colors, radii and font sizes as custom properties on .page.
- Lay out with flexbox and grid, with gap and padding, never absolute positions unless something really overlaps.
- Use real, specific text for this product. Never lorem ipsum. No emoji.
- Icons are inline SVG with stroke="currentColor". For photos use a plain colored block with an aria-label that says what belongs there.
- One clear action per screen, strong hierarchy, 4px spacing steps, at least 4.5:1 text contrast, 44px touch targets on phones.
- Avoid stock AI looks: no purple gradients, no glowing blobs, no card with an icon in a tinted circle repeated three times.
- When a project is open, read its styles, tokens and components first and match them.`;

/** The request the agent sees: the screens as they are now, then the ask. */
export function designPrompt(design: Design, ask: string, selection: { screen: string; html: string } | null): string {
  const parts: string[] = [];
  if (design.screens.length) {
    parts.push(
      `The canvas has these screens now, including the user's own edits:\n\n${design.screens.map(screenTag).join("\n\n")}`,
    );
  }
  const earlier = design.messages.slice(-8).map((message) => `${message.role === "user" ? "User" : "You"}: ${message.text}`);
  if (earlier.length) parts.push(`Earlier in this design:\n${earlier.join("\n")}`);
  if (selection) {
    parts.push(`The user selected this element in "${selection.screen}". Unless they say otherwise, change only it and return that whole screen:\n\n${selection.html}`);
  }
  parts.push(`Request: ${ask}`);
  return parts.join("\n\n---\n\n");
}

const attribute = (text: string) => text.replace(/&/g, "&amp;").replace(/"/g, "&quot;");

const screenTag = (screen: Screen) =>
  `<screen name="${attribute(screen.name)}" width="${screen.width}" height="${screen.height}">\n${screen.html}\n</screen>`;

export type DrawnScreen = Pick<Screen, "name" | "width" | "height" | "html">;

const clampSize = (value: string | undefined, otherwise: number) => {
  const number = Math.round(Number(value));
  return Number.isFinite(number) && number >= 40 ? Math.min(number, 8000) : otherwise;
};

/** Reads a reply. A screen still being written comes back too, so it can be
 *  shown while it is drawn. */
export function parseReply(reply: string): { text: string; screens: DrawnScreen[]; drawing: string | null } {
  const screens: DrawnScreen[] = [];
  let drawing: string | null = null;
  let text = "";
  let at = 0;
  const opening = /<screen\b([^>]*)>/gi;
  for (;;) {
    opening.lastIndex = at;
    const match = opening.exec(reply);
    if (!match) {
      text += reply.slice(at).replace(/<screen\b[^>]*$/i, "");
      break;
    }
    text += reply.slice(at, match.index);
    const read = (name: string) => new RegExp(`${name}\\s*=\\s*"([^"]*)"`, "i").exec(match[1])?.[1]?.replace(/&quot;/g, '"').replace(/&amp;/g, "&");
    const start = match.index + match[0].length;
    const end = reply.toLowerCase().indexOf("</screen>", start);
    const name = read("name")?.trim() || `Screen ${screens.length + 1}`;
    if (end < 0) drawing = name;
    screens.push({
      name,
      width: clampSize(read("width"), 390),
      height: clampSize(read("height"), 844),
      html: cleanHtml(reply.slice(start, end < 0 ? undefined : end)),
    });
    if (end < 0) break;
    at = end + "</screen>".length;
  }
  return { text: text.replace(/```(?:html)?/g, "").trim(), screens, drawing };
}

/** The frame that shows a screen can't run scripts; this keeps them out of the
 *  files a coding agent gets as well. */
export function cleanHtml(html: string): string {
  return html
    .replace(/<script\b[\s\S]*?(?:<\/script>|$)/gi, "")
    .replace(/<\/?(?:html|body|head|iframe|object|embed|base|meta|link)\b[^>]*>/gi, "")
    .replace(/<!doctype[^>]*>/gi, "")
    .replace(/\son[a-z]+\s*=\s*(?:"[^"]*"|'[^']*'|[^\s>]+)/gi, "")
    .replace(/((?:href|src)\s*=\s*["']?)\s*javascript:[^"'\s>]*/gi, "$1#")
    .trim();
}

/** Puts drawn screens on the canvas: same name replaces, new ones go beside. */
export function applyScreens(screens: Screen[], drawn: DrawnScreen[]): Screen[] {
  let next = [...screens];
  for (const item of drawn) {
    const existing = next.find((screen) => screen.name.toLowerCase() === item.name.toLowerCase());
    next = existing
      ? next.map((screen) => (screen === existing ? { ...screen, ...item, name: screen.name } : screen))
      : [...next, { id: crypto.randomUUID(), ...item, ...nextSpot(next) }];
  }
  return next;
}

/** A full page for one screen, used by the canvas and by the exported files. */
export function screenDocument(screen: Pick<Screen, "name" | "width" | "html">, extra = ""): string {
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=${screen.width}">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data: https:; style-src 'unsafe-inline' https://fonts.googleapis.com; font-src data: https://fonts.gstatic.com">
<title>${attribute(screen.name).replace(/</g, "&lt;")}</title>
<style>*,*::before,*::after{box-sizing:border-box}html,body{margin:0;min-height:100%}body{font-family:system-ui,-apple-system,"Segoe UI",Roboto,sans-serif;-webkit-font-smoothing:antialiased;background:#fff}button,input,textarea,select{font:inherit;color:inherit}body>:not(style):only-of-type{min-height:100vh}${extra}</style>
</head>
<body>
${screen.html}
</body>
</html>
`;
}

// ---------------------------------------------------------------------------
// Handing over to the coding agent
// ---------------------------------------------------------------------------

export type Tokens = { colors: [string, number][]; sizes: [string, number][]; radii: [string, number][]; spacing: [string, number][]; fonts: string[] };

const count = (values: string[]): [string, number][] => {
  const seen = new Map<string, number>();
  for (const value of values) seen.set(value, (seen.get(value) ?? 0) + 1);
  return [...seen].sort((a, b) => b[1] - a[1]);
};

/** The values a design uses, read from its CSS. */
export function readTokens(screens: Pick<Screen, "html">[]): Tokens {
  const css = screens
    .map(({ html }) => [...html.matchAll(/<style[^>]*>([\s\S]*?)<\/style>/gi)].map((match) => match[1]).join("\n") + [...html.matchAll(/style\s*=\s*"([^"]*)"/gi)].map((match) => `;${match[1]}`).join(""))
    .join("\n");
  const values = (property: string) => [...css.matchAll(new RegExp(`(?:^|[;{\\s])${property}\\s*:\\s*([^;}]+)`, "gi"))].map((match) => match[1].trim());
  const lengths = (property: string) => values(property).flatMap((value) => value.split(/\s+/)).filter((value) => /^\d*\.?\d+(px|rem|em|%)$/.test(value) && Number.parseFloat(value) > 0);
  return {
    colors: count([...css.matchAll(/#[0-9a-f]{3,8}\b|rgba?\([^)]*\)|hsla?\([^)]*\)|oklch\([^)]*\)/gi)].map((match) => match[0].toLowerCase())),
    sizes: count(lengths("font-size")),
    radii: count(lengths("border-radius")),
    spacing: count([...lengths("(?:row-|column-)?gap"), ...lengths("padding(?:-[a-z]+)?"), ...lengths("margin(?:-[a-z]+)?")]),
    fonts: [...new Set(values("font-family"))],
  };
}

const slug = (text: string) => text.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "").slice(0, 48) || "design";

/** Everything written to the project: one file per screen and a spec. */
export function handoffFiles(design: Design): { folder: string; files: { path: string; content: string }[] } {
  const folder = `.kode/designs/${slug(design.name)}`;
  const taken = new Set<string>();
  const named = design.screens.map((screen) => {
    let file = slug(screen.name);
    for (let index = 2; taken.has(file); index += 1) file = `${slug(screen.name)}-${index}`;
    taken.add(file);
    return { screen, file: `${file}.html` };
  });
  const tokens = readTokens(design.screens);
  const list = (items: [string, number][], limit: number) => items.slice(0, limit).map(([value, uses]) => `- \`${value}\` (${uses})`).join("\n") || "- none";
  const notes = design.messages.filter((message) => message.role === "user").map((message) => `- ${message.text.replace(/\s+/g, " ")}`);
  const readme = `# ${design.name}

Designed in Kontinue. Each HTML file is one screen at its real size, with the exact layout, text, colors and spacing.

## Screens

${named.map(({ screen, file }) => `- [${screen.name}](./${file}), ${screen.width} by ${screen.height}`).join("\n")}

## Values in use

Colors
${list(tokens.colors, 16)}

Text sizes
${list(tokens.sizes, 10)}

Corner radii
${list(tokens.radii, 8)}

Spacing
${list(tokens.spacing, 12)}

Fonts
${tokens.fonts.slice(0, 6).map((font) => `- ${font}`).join("\n") || "- system font"}
${notes.length ? `\n## What was asked for\n\n${notes.join("\n")}\n` : ""}
## Building it

1. Match the screens: structure, order, text, sizes, colors, spacing and radii.
2. Use this project's own components, tokens and conventions. Map the values above to existing tokens; add a token only when none fits.
3. Don't paste this HTML in as it is. It is the target, not the implementation.
4. Add what a still picture can't show: hover, focus, disabled, loading, empty and error states, keyboard use, and sizes between the screens given.
5. Compare the result with each screen file at the same width before finishing.
`;
  return {
    folder,
    files: [
      { path: `${folder}/README.md`, content: readme },
      ...named.map(({ screen, file }) => ({ path: `${folder}/${file}`, content: screenDocument(screen) })),
    ],
  };
}

/** Writes the files to the project and returns the prompt that points to them. */
export async function handOff(design: Design, root: string): Promise<string> {
  const { folder, files } = handoffFiles(design);
  for (const file of files) await writeFile(root, file.path, file.content);
  const names = design.screens.map((screen) => screen.name).join(", ");
  return `Build the "${design.name}" design (${names}). Read ${folder}/README.md first, then the HTML file for each screen in that folder, and match them using this project's own components and tokens.`;
}

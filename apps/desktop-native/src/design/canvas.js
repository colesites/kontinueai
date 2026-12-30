// The canvas of Design. Each screen is a real page in a frame, at its real size,
// so what you see is what a browser makes of the code your project gets.
// The app around it (src/ui/design.rs) calls K and hears `post`.
const K = (() => {
  const FILES = "/*FILES*/";
  const post = (said) => window.ipc?.postMessage(JSON.stringify(said));
  const $ = (id) => document.getElementById(id);
  const ground = $("ground"), world = $("world"), over = $("over"), empty = $("empty");
  const GAP = 96, BESIDE = 40, SLOP = 4;

  let css = "";
  let screens = [];
  /** What you changed by hand, in words an agent can follow. */
  let edits = [];
  let view = { x: 0, y: 0, z: 1 };
  let tool = "select";
  let dark = false;
  let drawing = "";
  /** What is selected: a screen (`node` null) or layers in it. `width` is set in a copy at another size. */
  let picked = [];
  let hover = null;
  let how = { all: "", state: "" };
  let typing = null, playing = null;
  let clip = [], look = null;
  const frames = new Map();
  const open = new Set();
  const ids = new WeakMap();
  const byId = new Map();
  let lastId = 0;

  const byScreen = (id) => screens.find((screen) => screen.id === id);
  const key = (id, width) => (width ? `${id}@${width}` : id);
  const base = (id) => frames.get(id);
  const esc = (text) => String(text).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
  const round = (n) => Math.round(n * 100) / 100;

  // ── Screens as pages ──────────────────────────────────────────────────────

  const parts = new WeakMap();
  /** A screen's own CSS and its markup. */
  const part = (screen) => {
    const had = parts.get(screen);
    if (had?.html === screen.html) return had;
    const styles = [];
    const body = screen.html.replace(/<style[^>]*>([\s\S]*?)<\/style>/gi, (_, text) => { styles.push(text.trim()); return ""; }).trim();
    const made = { html: screen.html, own: styles.join("\n"), body };
    parts.set(screen, made);
    return made;
  };
  const whole = (own, body) => (own.trim() ? `<style>\n${own.trim()}\n</style>\n${body}` : body);

  const RESET = `*,*::before,*::after{box-sizing:border-box}html,body{margin:0;min-height:100%}body{font-family:system-ui,-apple-system,"Segoe UI",Roboto,sans-serif;-webkit-font-smoothing:antialiased;background:var(--background,#fff);color:var(--foreground,inherit)}button,input,textarea,select{font:inherit;color:inherit}img,svg,video{max-width:100%}body>:only-child{min-height:100vh}`;
  const HIDE = `[data-hidden]{display:none!important}`;
  // Scripts have to be allowed for the canvas to hear a page; the policy below lets none run.
  const SOURCES = `data: blob: https: http://localhost:* http://127.0.0.1:* ${FILES}`;
  const shell = () => `<!doctype html><html><head><meta charset="utf-8"><base href="${FILES}"><meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'none'; img-src ${SOURCES}; media-src ${SOURCES}; font-src ${SOURCES}; style-src 'unsafe-inline' https://fonts.googleapis.com"><style>${RESET}${HIDE}</style><style id="k-shared"></style><style id="k-own"></style></head><body></body></html>`;

  const widths = (screen) => [null, ...(screen.also || [])];
  /** Where a copy at another size stands: beside its screen. */
  const spot = (screen, width) => {
    let x = screen.x;
    for (const one of widths(screen)) {
      if (one === width) return { x, y: screen.y, width: one || screen.width };
      x += (one || screen.width) + BESIDE;
    }
    return { x: screen.x, y: screen.y, width: screen.width };
  };
  const extent = (screen) => widths(screen).reduce((sum, one) => sum + (one || screen.width) + BESIDE, -BESIDE);

  const fill = (frame) => {
    const screen = byScreen(frame.id);
    const { doc } = frame;
    if (!screen || !doc?.body) return;
    const { own, body } = part(screen);
    const root = doc.documentElement;
    const htmlClass = `${screen.htmlClass || ""}${dark ? " dark" : ""}`.trim();
    if (root.className !== htmlClass) root.className = htmlClass;
    if (root.dataset.theme !== (dark ? "dark" : "light")) root.dataset.theme = dark ? "dark" : "light";
    root.style.colorScheme = dark ? "dark" : "light";
    if (doc.body.className !== (screen.bodyClass || "")) doc.body.className = screen.bodyClass || "";
    const shared = doc.getElementById("k-shared"), mine = doc.getElementById("k-own");
    if (shared.textContent !== css) shared.textContent = css;
    if (mine.textContent !== own) mine.textContent = own;
    if (frame.shown !== body) {
      // An edit by hand changed the elements already; writing them again would lose what is selected.
      if (doc.body.innerHTML.trim() !== body) doc.body.innerHTML = body;
      frame.shown = body;
    }
    settle(frame);
  };

  const settle = (frame) => {
    const screen = byScreen(frame.id);
    if (!screen || !frame.doc?.body) return;
    const at = spot(screen, frame.width);
    Object.assign(frame.el.style, { left: `${at.x}px`, top: `${at.y}px`, width: `${at.width}px`, height: `${screen.height}px` });
    frame.x = at.x; frame.y = at.y; frame.wide = at.width;
    const tall = playing ? screen.height : Math.max(screen.height, Math.min(frame.doc.documentElement.scrollHeight, 14000));
    frame.el.style.height = `${tall}px`;
    frame.tall = tall;
  };

  const show = () => {
    const wanted = new Set(screens.flatMap((screen) => widths(screen).map((width) => key(screen.id, width))));
    for (const [name, frame] of frames) if (!wanted.has(name)) { frame.el.remove(); frames.delete(name); }
    for (const screen of screens) for (const width of widths(screen)) {
      const name = key(screen.id, width);
      const had = frames.get(name);
      if (had) { fill(had); continue; }
      const el = document.createElement("iframe");
      el.setAttribute("sandbox", "allow-same-origin allow-scripts");
      el.title = screen.name;
      el.tabIndex = -1;
      const frame = { id: screen.id, width, el, doc: null, shown: null, x: 0, y: 0, wide: screen.width, tall: screen.height };
      frames.set(name, frame);
      el.addEventListener("load", () => { frame.doc = el.contentDocument; frame.shown = null; listen(frame); fill(frame); frame.doc.fonts?.ready.then(() => { settle(frame); draw(); }); tell(); draw(); });
      el.srcdoc = shell();
      const at = spot(screen, width);
      Object.assign(frame, { x: at.x, y: at.y });
      Object.assign(el.style, { left: `${at.x}px`, top: `${at.y}px`, width: `${at.width}px`, height: `${screen.height}px` });
      world.append(el);
    }
    empty.hidden = screens.length > 0;
    draw();
  };

  // ── Layers ────────────────────────────────────────────────────────────────

  const INLINE = /^(b|strong|i|em|u|s|a|span|small|mark|code|sub|sup|br|abbr|time|kbd)$/i;
  const isLayer = (node) => node?.nodeType === 1 && !/^(style|script|template|br|wbr|source|option)$/i.test(node.tagName) && !(node.ownerSVGElement);
  const hasWords = (node) => [...node.childNodes].some((one) => one.nodeType === 3 && one.textContent.trim());
  const isText = (node) => isLayer(node) && !/^(svg|img|video|input|textarea|select|hr|canvas)$/i.test(node.tagName) && hasWords(node) && [...node.children].every((child) => INLINE.test(child.tagName) || child.tagName.toLowerCase() === "svg");
  const kids = (node) => (/^(svg|img|input|textarea|select)$/i.test(node.tagName) || isText(node) ? [...node.children].filter((one) => one.tagName.toLowerCase() === "svg" && isText(node)) : [...node.children].filter(isLayer));
  const isBox = (node) => isLayer(node) && !/^(svg|img|video|input|textarea|select|hr|canvas|p|h[1-6])$/i.test(node.tagName) && !isText(node);
  /** The one element that is the page itself. */
  const rootOf = (frame) => { const all = [...(frame?.doc?.body?.children || [])].filter(isLayer); return all.length === 1 && isBox(all[0]) ? all[0] : frame?.doc?.body; };

  const title = (words) => { const said = words.replace(/[-_]+/g, " ").trim(); return said.charAt(0).toUpperCase() + said.slice(1); };
  const nameOf = (node) => {
    if (node.dataset?.name) return node.dataset.name;
    const tag = node.tagName.toLowerCase();
    const said = (node.innerText || node.textContent || "").replace(/\s+/g, " ").trim();
    if (tag === "svg") return "Icon";
    if (tag === "img") return node.alt || "Picture";
    if (/^(input|textarea|select)$/.test(tag)) return node.placeholder || node.getAttribute("aria-label") || "Field";
    if (isText(node) || /^(button|a)$/.test(tag)) return said.slice(0, 40) || title(tag);
    const own = [...node.classList].find((one) => !/^(sm|md|lg|xl|flex|grid|items|justify|gap|p|px|py|m|mx|my|w|h|bg|text|rounded|border|shadow)(-|:|$)/.test(one));
    return own ? title(own) : /^(div|span)$/.test(tag) ? (getStyle(node)?.display.includes("grid") ? "Grid" : "Box") : title(tag);
  };
  const getStyle = (node) => node.ownerDocument.defaultView?.getComputedStyle(node);
  const idOf = (node) => { let id = ids.get(node); if (!id) { id = `L${(lastId += 1)}`; ids.set(node, id); } byId.set(id, node); return id; };

  const pathOf = (node) => { const path = []; for (let now = node; now && now.tagName !== "BODY"; now = now.parentElement) path.unshift([...now.parentElement.children].indexOf(now)); return path; };
  const at = (frame, path) => path.reduce((now, index) => now?.children[index], frame?.doc?.body) || null;
  const frameOf = (one) => frames.get(key(one.screen, one.width));
  /** The element edits are made on: the screen's own, also when a copy is selected. */
  const real = (one) => (!one.node ? null : one.width ? at(base(one.screen), pathOf(one.node)) : one.node);
  const same = (a, b) => a && b && a.screen === b.screen && (a.width || 0) === (b.width || 0) && a.node === b.node;
  const box = (frame, node) => { const r = node ? node.getBoundingClientRect() : { left: 0, top: 0, width: frame.wide, height: frame.tall }; return { x: frame.x + r.left, y: frame.y + r.top, w: r.width, h: r.height }; };
  const free = (node) => /absolute|fixed/.test(getStyle(node)?.position || "");
  const locked = (node) => !!node?.closest?.("[data-locked]");

  // ── History, and what the app is told ─────────────────────────────────────

  const snap = () => ({ css, screens: screens.map((screen) => ({ ...screen })), edits: edits.slice() });
  let past = [], ahead = [], now = null, grouped = "", groupedAt = 0;
  let sent = { css: null, screens: new Map() }, timer = 0;

  /** Keeps a change. Ones with the same `group` in a row are one step back. */
  const keep = (group = "") => {
    const fresh = performance.now();
    if (now && !(group && group === grouped && fresh - groupedAt < 900)) { past.push(now); if (past.length > 200) past.shift(); }
    [grouped, groupedAt, ahead] = [group, fresh, []];
    now = snap();
    save();
  };
  const save = () => {
    clearTimeout(timer);
    timer = setTimeout(() => {
      const changed = screens.filter((screen) => JSON.stringify(screen) !== sent.screens.get(screen.id));
      const gone = [...sent.screens.keys()].filter((id) => !byScreen(id));
      post({ type: "changed", css: css === sent.css ? null : css, screens: changed, gone, order: screens.map((screen) => screen.id), edits, undo: past.length > 0, redo: ahead.length > 0 });
      sent = { css, screens: new Map(screens.map((screen) => [screen.id, JSON.stringify(screen)])) };
      tokens();
    }, 140);
    tell();
  };
  const go = (from, to) => {
    if (!from.length) return;
    to.push(now);
    now = from.pop();
    grouped = "";
    const was = picked.map((one) => ({ ...one, path: one.node ? pathOf(one.node) : null }));
    css = now.css; screens = now.screens.map((screen) => ({ ...screen })); edits = now.edits.slice();
    show();
    picked = was.filter((one) => frameOf(one)).map((one) => ({ screen: one.screen, width: one.width, node: one.path ? at(frameOf(one), one.path) : null })).filter((one, n) => one.node || !was[n].path);
    save(); draw();
  };

  /** Reads a screen's elements back into its text after they were changed. */
  const read = (id) => {
    const screen = byScreen(id), frame = base(id);
    if (!screen || !frame?.doc) return;
    const body = frame.doc.body.innerHTML.trim();
    screen.html = whole(part(screen).own, body);
    frame.shown = body;
    for (const width of screen.also || []) { const copy = frames.get(key(id, width)); if (copy) mirror(copy); }
    settle(frame);
  };
  /** A copy shows the same elements; what is selected in it stays selected. */
  const mirror = (frame) => {
    const held = picked.map((one) => (one.node && frameOf(one) === frame ? pathOf(one.node) : null));
    fill(frame);
    held.forEach((path, n) => { if (path) picked[n] = { ...picked[n], node: at(frame, path) }; });
    picked = picked.filter((one, n) => !held[n] || one.node);
  };

  const note = (screen, node, what, from, to, where = "") => {
    const layer = node ? nameOf(node) : "the screen";
    const selector = node ? (node.id ? `#${node.id}` : node.classList.length ? `.${[...node.classList].join(".")}` : node.tagName.toLowerCase()) : "";
    // What came and went by hand is nothing to tell.
    if (what === "removed" && edits.some((one) => one.screen === screen && one.layer === layer && one.what === "added")) { edits = edits.filter((one) => !(one.screen === screen && one.layer === layer)); return; }
    const had = edits.find((one) => one.screen === screen && one.selector === selector && one.layer === layer && one.what === what && one.where === where);
    if (had) { had.to = to; edits = edits.filter((one) => one !== had || one.from !== one.to).map((one) => ({ ...one })); } else if (from !== to) edits.push({ screen, layer, selector, what, from, to, where });
  };

  // ── Style, written into the rules a person would write ────────────────────

  const sheets = new Map();
  const parsed = (text) => { let had = sheets.get(text); if (!had) { had = Css.parse(text); sheets.set(text, had); if (sheets.size > 60) sheets.delete(sheets.keys().next().value); } return had; };
  const media = (screen, width) => (width ? `@media (${width < screen.width ? "max" : "min"}-width: ${width}px)` : "");
  const matches = (node, selector) => { try { return node.matches(selector); } catch { return false; } };

  /** Every rule that speaks about an element, weakest first. */
  const about = (node, own) => {
    const all = [];
    [css, own].forEach((text, sheet) => Css.rules(parsed(text)).forEach((one, order) => {
      for (const selector of Css.split(one.node.rule, ",")) {
        const [plain, state] = Css.state(selector);
        if (/::/.test(plain) || !matches(node, plain || "*")) continue;
        all.push({ rule: one.node, at: one.at, state, sheet, order: sheet * 1e6 + order, weight: Css.weight(selector), alone: !one.node.rule.includes(",") });
        break;
      }
    }));
    return all.sort((a, b) => a.weight - b.weight || a.order - b.order);
  };
  const says = (one, name) => { for (let n = one.rule.set.length - 1; n >= 0; n -= 1) if (one.rule.set[n][0] === name || Css.covers(one.rule.set[n][0], name)) return one.rule.set[n]; return null; };
  /** The value a property was given, as written: `var(--accent)`, not the colour. */
  const given = (rules, node, name, view) => {
    const inline = node.style.getPropertyValue(name);
    if (inline) return inline;
    for (let n = rules.length - 1; n >= 0; n -= 1) {
      const one = rules[n];
      if (one.state || (one.at && !(one.at.startsWith("@media") && view.matchMedia(one.at.slice(6).trim()).matches))) continue;
      const found = says(one, name);
      if (found) return found[1];
    }
    return "";
  };

  const taken = (name) => css.includes(`.${name}`) || screens.some((screen) => new RegExp(`[\\s".]${name}[\\s".{:,>]`).test(screen.html));
  const fresh = (node) => {
    const from = (node.classList[0] || (isText(node) ? { H1: "title", H2: "heading", H3: "heading", BUTTON: "button", A: "link" }[node.tagName] || "text" : { IMG: "picture", BUTTON: "button", INPUT: "field", SVG: "icon", svg: "icon" }[node.tagName] || "box")).replace(/-\d+$/, "").replace(/[^\w-]/g, "") || "box";
    for (let n = node.classList[0] ? 2 : 1; ; n += 1) { const name = n === 1 ? from : `${from}-${n}`; if (!taken(name)) return name; }
  };
  /** Names given here, whose rules go when the last layer with them does. */
  const made_ = new Set();
  const prune = (id) => {
    const screen = byScreen(id), frame = base(id);
    if (!screen || !frame?.doc) return;
    const { own, body } = part(screen), list = Css.parse(own);
    const dead = (node) => node.rule && made_.has(/^\.([\w-]+)/.exec(node.rule)?.[1]) && !frame.doc.querySelector(Css.state(node.rule)[0]);
    const keepers = (nodes) => nodes.filter((node) => !dead(node)).map((node) => (node.nodes ? { ...node, nodes: keepers(node.nodes) } : node));
    if (![...made_].some((name) => own.includes(`.${name}`))) return;
    screen.html = whole(Css.write(keepers(list)), body);
  };
  const block = (nodes, at) => { let had = nodes.find((node) => node.at === at); if (!had) nodes.push((had = { at, nodes: [] })); return had.nodes; };

  /** Changes how layers of one screen look, for one state and size, there or everywhere they are used. */
  const restyle = (screen, nodes, set, { all = "", state = "", width = null } = {}) => {
    const where = media(screen, width);
    let own = part(screen).own;
    const mine = Css.parse(own), ours = Css.parse(css);
    const every = [...frames.values()].filter((frame) => !frame.width && frame.doc);
    const owned = (rule, shared) => { let count = 0; for (const frame of every) { if (!shared && frame.id !== screen.id) continue; try { for (const found of frame.doc.querySelectorAll(Css.state(rule)[0])) { count += 1; if (!nodes.includes(found)) return false; } } catch { return false; } } return count === nodes.length; };
    const told = { ":hover": "on hover", ":focus-visible": "when focused", ":active": "while pressed", ":disabled": "when disabled" }[state] || "";
    const scope = [told, width ? `at ${width}px wide` : "", all ? `everywhere .${all} is used` : ""].filter(Boolean).join(", ");
    const target = () => {
      if (all) {
        for (const list of [ours, mine]) {
          const found = Css.rules(list).filter((one) => one.at === where && one.node.rule === `.${all}${state}`).pop();
          if (found) return found.node;
        }
        const home = Css.rules(ours).some((one) => one.node.rule.includes(`.${all}`)) ? ours : mine;
        const made = { rule: `.${all}${state}`, set: [] };
        (where ? block(home, where) : home).push(made);
        return made;
      }
      for (const [list, shared] of [[mine, false], [ours, true]]) {
        const found = Css.rules(list).filter((one) => one.at === where && !one.node.rule.includes(",") && Css.state(one.node.rule)[1] === state && /\.[\w-]+$/.test(Css.state(one.node.rule)[0]) && owned(one.node.rule, shared)).pop();
        if (found) return found.node;
      }
      let name = nodes.map((node) => [...node.classList]).reduce((a, b) => a.filter((one) => b.includes(one))).find((one) => owned(`.${one}`, true));
      if (!name) { name = fresh(nodes[0]); made_.add(name); for (const node of nodes) node.classList.add(name); }
      const made = { rule: `.${name}${state}`, set: [] };
      (where ? block(mine, where) : mine).push(made);
      return made;
    };
    const rule = target();
    const strongest = Math.max(0, ...nodes.flatMap((node) => about(node, own).filter((one) => one.rule.rule !== rule.rule && Object.keys(set).some((name) => says(one, name))).map((one) => one.weight)));
    for (const [name, value] of Object.entries(set)) {
      for (const node of nodes) {
        const had = given(about(node, own), node, name, node.ownerDocument.defaultView) || getStyle(node)?.getPropertyValue(name) || "";
        if (!state) { node.style.removeProperty(name); if (!node.getAttribute("style")) node.removeAttribute("style"); }
        if (node === nodes[0]) note(screen.name, node, name, had, value ?? "not set", scope);
      }
      Css.put(rule, name, value);
    }
    // Strong enough to be seen, and no stronger.
    const class_ = /\.[\w-]+/.exec(rule.rule)?.[0];
    for (let n = 0; class_ && n < 4 && Css.weight(rule.rule) < strongest; n += 1) rule.rule = rule.rule.replace(class_, class_ + class_);
    own = Css.write(mine);
    css = Css.write(ours);
    screen.html = whole(own, part(screen).body);
  };

  const change = (set, more = {}, group = "") => {
    const by = new Map();
    for (const one of picked) { const node = real(one); if (node && !locked(node)) { const name = `${one.screen}|${one.width || ""}`; by.set(name, [...(by.get(name) || []), node]); } }
    if (!by.size) return;
    for (const [name, nodes] of by) {
      const [id, width] = name.split("|");
      const screen = byScreen(id);
      const mine = typeof set === "function" ? null : set;
      if (mine) restyle(screen, nodes, mine, { all: how.all, state: how.state, width: Number(width) || null, ...more });
      else for (const node of nodes) restyle(screen, [node], set(node), { all: how.all, state: how.state, width: Number(width) || null, ...more });
      read(id);
    }
    for (const frame of frames.values()) fill(frame);
    keep(group);
    draw();
  };

  // ── What the app shows about a selection ──────────────────────────────────

  // Any way to write a colour as #rrggbb or #rrggbbaa, for the app's own swatches.
  const brush = Object.assign(document.createElement("canvas"), { width: 1, height: 1 }).getContext("2d", { willReadFrequently: true });
  const hexes = new Map();
  const hex = (value) => {
    if (!value) return "";
    if (hexes.has(value)) return hexes.get(value);
    brush.clearRect(0, 0, 1, 1); brush.fillStyle = "#000"; brush.fillStyle = value; brush.fillRect(0, 0, 1, 1);
    const [r, g, b, a] = brush.getImageData(0, 0, 1, 1).data;
    const said = a === 0 ? "" : `#${[r, g, b, ...(a < 255 ? [a] : [])].map((n) => n.toString(16).padStart(2, "0")).join("")}`;
    if (hexes.size > 500) hexes.clear();
    hexes.set(value, said);
    return said;
  };
  const SHADOWS = ["none", "0 1px 2px rgba(0,0,0,0.08)", "0 8px 24px -8px rgba(0,0,0,0.18)", "0 24px 56px -16px rgba(0,0,0,0.28)"];
  const px = (value) => { const n = Number.parseFloat(value); return Number.isFinite(n) ? round(n) : 0; };
  const across = (node) => { const style = node && getStyle(node); return style?.display.includes("flex") ? (style.flexDirection.startsWith("row") ? "row" : "column") : style?.display.includes("grid") ? "grid" : "block"; };

  const sizing = (node, rules, side) => {
    const wide = side === "width";
    const said = given(rules, node, side, node.ownerDocument.defaultView);
    const style = getStyle(node), parent = across(node.parentElement);
    const along = parent === (wide ? "row" : "column");
    if (free(node)) return /px|rem|em$/.test(said) ? "fixed" : said.includes("%") ? "fill" : "hug";
    if (/%$/.test(said)) return "fill";
    if (along && Number(style.flexGrow) > 0) return "fill";
    if (/^(-?[\d.]+(px|rem|em|vh|vw)|calc|clamp|min|max)/.test(said)) return "fixed";
    if (said === "fit-content" || said === "max-content") return "hug";
    if (parent === (wide ? "column" : "row") && ["stretch", "normal"].includes(style.alignSelf === "auto" ? getStyle(node.parentElement).alignItems : style.alignSelf)) return "fill";
    if (wide && (parent === "block" || parent === "grid") && !/inline/.test(style.display)) return "fill";
    return "hug";
  };

  const facts = (one) => {
    const frame = frameOf(one), screen = byScreen(one.screen), node = one.node;
    const own = real(one), rules = about(own, part(screen).own), style = getStyle(node), r = node.getBoundingClientRect();
    const view = frame.doc.defaultView;
    const says_ = (name) => { const said = given(rules, own, name, view); return /^var\(\s*(--[\w-]+)/.exec(said)?.[1] || ""; };
    // A state or a size you are looking at shows its own values first.
    const inState = (name, plain) => { if (!how.state) return plain; const found = rules.filter((one_) => one_.state === how.state).reverse().map((one_) => says(one_, name)).find(Boolean); return found ? found[1] : plain; };
    const like = [...own.classList].map((name) => { let count = 0; for (const each of frames.values()) if (!each.width && each.doc) count += each.doc.getElementsByClassName(name).length; return { name, count }; }).filter((each) => each.count > 1).sort((a, b) => a.count - b.count);
    const pixels = own.style.boxShadow || given(rules, own, "box-shadow", view) || "none";
    const line = Math.max(px(style.borderTopWidth), px(style.borderBottomWidth), px(style.borderLeftWidth), px(style.borderRightWidth));
    return {
      w: Math.round(r.width), h: Math.round(r.height), wmode: sizing(node, rules, "width"), hmode: sizing(node, rules, "height"),
      free: free(node), x: Math.round(node.offsetLeft ?? 0), y: Math.round(node.offsetTop ?? 0),
      holds: isBox(node), layout: across(node), wrap: style.flexWrap === "wrap", gap: px(style.rowGap), align: style.alignItems.replace("normal", "stretch"), justify: style.justifyContent.replace("normal", "flex-start"),
      columns: style.display.includes("grid") ? style.gridTemplateColumns.split(" ").filter(Boolean).length : 0,
      pt: px(style.paddingTop), pr: px(style.paddingRight), pb: px(style.paddingBottom), pl: px(style.paddingLeft),
      text: isText(node) || /^(input|textarea|select|button|a)$/i.test(node.tagName), icon: node.tagName.toLowerCase() === "svg", picture: node.tagName === "IMG",
      font: style.fontFamily.split(",")[0].replace(/["']/g, ""), size: px(style.fontSize), weight: Number(style.fontWeight), line: style.lineHeight === "normal" ? 0 : round(px(style.lineHeight) / px(style.fontSize)), spacing: style.letterSpacing === "normal" ? 0 : px(style.letterSpacing), side: /center|right|end/.exec(style.textAlign)?.[0].replace("end", "right") || "left",
      color: inState("color", style.color), colorToken: says_("color"), fill: inState("background", inState("background-color", style.backgroundColor)), fillToken: says_("background-color") || says_("background"), image: style.backgroundImage !== "none",
      line_: line, lineColor: inState("border-color", style.borderTopColor), lineToken: says_("border-color"), radius: px(style.borderTopLeftRadius), radiusToken: says_("border-radius"),
      shadow: pixels === "none" ? 0 : Math.max(0, SHADOWS.indexOf(pixels)) || 4, opacity: Math.round(Number(inState("opacity", style.opacity)) * 100), blur: px(/blur\(([\d.]+)px/.exec(style.backdropFilter || style.webkitBackdropFilter || "")?.[1]), clips: style.overflow !== "visible",
      inkHex: hex(inState("color", style.color)), fillHex: hex(inState("background", inState("background-color", style.backgroundColor))), lineHex: hex(inState("border-color", style.borderTopColor)),
      hidden: own.hasAttribute("data-hidden"), like, go: own.getAttribute("data-go") || "", locked: locked(own), css: rules.filter((each) => each.rule.set.length).slice(-4).map((each) => Css.write([each.at ? { at: each.at, nodes: [each.rule] } : each.rule])).join("\n"),
    };
  };

  // Behind another window there are no frames; what an agent draws is told all the same.
  const frame = (act) => document.hidden ? setTimeout(act, 30) : requestAnimationFrame(act);
  let telling = 0;
  const tell = () => { if (!telling) telling = frame(() => { telling = 0; layers(); selection(); }); };
  document.addEventListener("visibilitychange", () => { if (telling) { cancelAnimationFrame(telling); telling = 0; tell(); } if (drawn) { cancelAnimationFrame(drawn); drawn = 0; draw(); } });
  const selection = () => {
    const one = picked[0];
    const screen = one && byScreen(one.screen);
    const said = { type: "selection", count: picked.length, zoom: Math.round(view.z * 100), typing: !!typing, state: how.state, all: how.all };
    if (screen) said.screen = { id: screen.id, name: screen.name, width: one.width || screen.width, height: screen.height, also: screen.also || [], copy: !!one.width, of: screen.of || "", source: screen.source || "" };
    if (one?.node?.isConnected) Object.assign(said, { name: picked.length > 1 ? `${picked.length} layers` : nameOf(one.node), facts: facts(one) });
    post(said);
  };
  const layers = () => {
    const rows = [];
    const chosen = new Set(picked.map((one) => real(one)).filter(Boolean));
    for (const node of chosen) for (let up = node.parentElement; up && up.tagName !== "BODY"; up = up.parentElement) open.add(idOf(up));
    byId.clear();
    const add = (node, depth, screen) => {
      if (rows.length > 1200) return;
      const inner = kids(node), id = idOf(node), unfolded = open.has(id);
      const tag = node.tagName.toLowerCase();
      rows.push({ id, screen: screen.id, depth, name: nameOf(node), kind: isText(node) ? "text" : tag === "svg" ? "icon" : tag === "img" ? "picture" : /^(input|textarea|select)$/.test(tag) ? "field" : across(node), kids: inner.length > 0, open: unfolded, hidden: node.hasAttribute("data-hidden"), locked: node.hasAttribute("data-locked"), on: chosen.has(node) });
      if (unfolded) for (const child of inner) add(child, depth + 1, screen);
    };
    for (const screen of [...screens].sort((a, b) => a.y - b.y || a.x - b.x)) {
      const root = rootOf(base(screen.id));
      const folded = open.has(`-${screen.id}`);
      rows.push({ id: screen.id, screen: screen.id, depth: 0, name: screen.name, kind: "screen", kids: !!root?.children.length, open: !folded, hidden: false, locked: false, on: picked.some((one) => one.screen === screen.id && !one.node) });
      if (!folded && root) for (const child of kids(root)) add(child, 1, screen);
    }
    post({ type: "layers", rows });
  };
  let toldTokens = "";
  const tokens = () => {
    const list = new Map();
    for (const { node, at: where } of Css.rules(parsed(css))) {
      const night = /\.dark|dark["']?\]/.test(node.rule) || /prefers-color-scheme:\s*dark/.test(where);
      if (!night && !/^(:root|html|body|\.page)$/.test(node.rule)) continue;
      for (const [name, value] of node.set) if (name.startsWith("--")) list.set(name, { name, value: "", dark: "", ...list.get(name), [night ? "dark" : "value"]: value });
    }
    const root = base(screens[0]?.id)?.doc?.documentElement;
    const probe = root?.ownerDocument.createElement("i");
    if (probe) root.append(probe);
    const all = [...list.values()].filter((one) => one.value).map((one) => {
      let seen = "", night = "";
      if (probe) { probe.style.color = ""; probe.style.color = `var(${one.name})`; const plain = getStyle(root).getPropertyValue(one.name).trim(); if (CSS.supports("color", plain)) seen = getStyle(probe).color; }
      // Both sides of it, whichever the canvas shows now.
      const plain = (value) => { if (!probe || !value) return ""; probe.style.color = ""; probe.style.color = value; return probe.style.color ? hex(getStyle(probe).color) : ""; };
      const lit = seen ? plain(one.value) || hex(seen) : "";
      if (seen) night = plain(one.dark);
      return { ...one, color: seen, light: lit, night, uses: (screens.map((screen) => screen.html).join("") + css).split(`var(${one.name}`).length - 1 };
    });
    probe?.remove();
    const said = JSON.stringify(all);
    if (said !== toldTokens) { toldTokens = said; post({ type: "tokens", list: all }); }
  };

  // ── Looking around ────────────────────────────────────────────────────────

  const inWorld = (x, y) => ({ x: (x - view.x) / view.z, y: (y - view.y) / view.z });
  const move = (next) => { view = next; world.style.transform = `translate(${view.x}px,${view.y}px) scale(${view.z})`; draw(); };
  const zoomAt = (x, y, z) => { const to = Math.max(0.03, Math.min(16, z)); move({ z: to, x: x - ((x - view.x) / view.z) * to, y: y - ((y - view.y) / view.z) * to }); selectionSoon(); };
  let soon = 0;
  const selectionSoon = () => { clearTimeout(soon); soon = setTimeout(selection, 120); };
  const fit = (boxes, most = 1) => {
    const { clientWidth: w, clientHeight: h } = ground;
    if (!boxes.length || !w) return move({ x: w / 2, y: h / 2, z: 1 });
    const left = Math.min(...boxes.map((one) => one.x)), top = Math.min(...boxes.map((one) => one.y));
    const right = Math.max(...boxes.map((one) => one.x + one.w)), bottom = Math.max(...boxes.map((one) => one.y + one.h));
    const z = Math.max(0.03, Math.min(most, (w - 96) / (right - left), (h - 112) / (bottom - top)));
    move({ z, x: (w - (right - left) * z) / 2 - left * z, y: (h - (bottom - top) * z) / 2 - top * z + 10 });
    selectionSoon();
  };
  const everything = () => [...frames.values()].map((frame) => box(frame, null));

  // ── What lies over the pages: names, outlines, handles ────────────────────

  let guides = [], marquee = null, line = null, drawnBox = null, spaces = true, alt = false, drawn = 0;
  const draw = () => { if (!drawn) drawn = frame(paint); };
  const px_ = (b) => `left:${b.x * view.z + view.x}px;top:${b.y * view.z + view.y}px;width:${b.w * view.z}px;height:${b.h * view.z}px`;
  const paint = () => {
    drawn = 0;
    if (playing) return;
    const out = [];
    for (const frame of frames.values()) {
      const screen = byScreen(frame.id);
      if (!screen) continue;
      const on = picked.some((one) => one.screen === frame.id && !one.node && (one.width || null) === frame.width);
      out.push(`<div class="name${on ? " on" : ""}" data-do="screen" data-screen="${frame.id}" data-width="${frame.width || ""}" style="left:${frame.x * view.z + view.x}px;top:${frame.y * view.z + view.y - 23}px;max-width:${Math.max(56, frame.wide * view.z)}px">${esc(frame.width ? `${frame.width}` : screen.name)}${drawing === screen.name && !frame.width ? "<i>drawing</i>" : ""}</div>`);
    }
    if (hover && !picked.some((one) => same(one, hover)) && !typing && hover.node?.isConnected !== false && frameOf(hover)) out.push(`<div class="box hover" style="${px_(box(frameOf(hover), hover.node))}"></div>`);
    if (!typing) {
      picked = picked.filter((one) => frameOf(one) && (!one.node || one.node.isConnected));
      for (const one of picked) {
        const b = box(frameOf(one), one.node);
        out.push(`<div class="box" style="${px_(b)}"></div>`);
      }
      if (how.all && picked[0]) for (const frame of frames.values()) if (!frame.width) for (const node of frame.doc?.getElementsByClassName(how.all) || []) if (!picked.some((one) => real(one) === node)) out.push(`<div class="box also" style="${px_(box(frame, node))}"></div>`);
      if (picked.length === 1) out.push(handles(picked[0]));
      else if (picked.length > 1) { const all = picked.map((one) => box(frameOf(one), one.node)); const x = Math.min(...all.map((b) => b.x)), y = Math.min(...all.map((b) => b.y)); out.push(`<div class="box hover" style="${px_({ x, y, w: Math.max(...all.map((b) => b.x + b.w)) - x, h: Math.max(...all.map((b) => b.y + b.h)) - y })}"></div>`); }
      if (alt && hover && picked.length === 1 && !same(hover, picked[0]) && frameOf(hover)) out.push(distances(box(frameOf(picked[0]), picked[0].node), box(frameOf(hover), hover.node)));
    }
    if (line) out.push(`<div class="line" style="left:${line.x * view.z + view.x - 1}px;top:${line.y * view.z + view.y - 1}px;width:${Math.max(2, line.w * view.z)}px;height:${Math.max(2, line.h * view.z)}px"></div>`);
    for (const g of guides) out.push(`<div class="guide" style="left:${g.x * view.z + view.x}px;top:${g.y * view.z + view.y}px;width:${Math.max(1, g.w * view.z)}px;height:${Math.max(1, g.h * view.z)}px"></div>`);
    for (const b of [marquee, drawnBox]) if (b) out.push(`<div class="draw" style="${px_(b)}"></div>`);
    if (drawnBox) out.push(tag(drawnBox, `${Math.round(drawnBox.w)} × ${Math.round(drawnBox.h)}`));
    over.innerHTML = out.join("");
  };
  const tag = (b, words) => `<div class="tag" style="left:${(b.x + b.w / 2) * view.z + view.x}px;top:${(b.y + b.h) * view.z + view.y + 8}px">${words}</div>`;
  const handles = (one) => {
    const frame = frameOf(one), b = box(frame, one.node), left = b.x * view.z + view.x, top = b.y * view.z + view.y, w = b.w * view.z, h = b.h * view.z;
    if (one.node && locked(real(one))) return tag(b, "Locked");
    let out = "";
    if (one.node && isBox(one.node) && spaces && w > 60 && h > 40 && !how.state) out += gaps(one, frame, b);
    const grips = one.width ? [] : one.node ? [["nw", 0, 0], ["n", 0.5, 0], ["ne", 1, 0], ["e", 1, 0.5], ["se", 1, 1], ["s", 0.5, 1], ["sw", 0, 1], ["w", 0, 0.5]] : [["e", 1, 0.5], ["se", 1, 1], ["s", 0.5, 1]];
    for (const [edge, fx, fy] of grips) if ((edge.length === 2 || (fx === 0.5 ? w > 26 : h > 26)) && (one.node ? free(one.node) || !/[nw]/.test(edge) : true)) out += `<div class="grip" data-do="size" data-edge="${edge}" style="left:${left + w * fx}px;top:${top + h * fy}px;cursor:${{ n: "ns", s: "ns", e: "ew", w: "ew", nw: "nwse", se: "nwse", ne: "nesw", sw: "nesw" }[edge]}-resize"></div>`;
    if (one.node && isBox(one.node) && w > 46 && h > 46) { const inset = Math.max(12, Math.min(px(getStyle(one.node).borderTopLeftRadius) * view.z * 0.6, w / 2, h / 2)); out += `<div class="round" data-do="round" title="Corner" style="left:${left + inset}px;top:${top + inset}px"></div>`; }
    return out + tag(b, `${Math.round(b.w)} × ${Math.round(b.h)}`);
  };
  /** Padding and gaps you can take hold of. */
  const gaps = (one, frame, b) => {
    if (!hover || !(hover.node === one.node || one.node.contains(hover.node))) return "";
    const style = getStyle(one.node), [pt, pr, pb, pl] = ["Top", "Right", "Bottom", "Left"].map((side) => px(style[`padding${side}`]));
    const out = [];
    const strip = (what, x, y, w, h, cursor) => { if (w * view.z >= 3 && h * view.z >= 3) out.push(`<div class="space" data-do="${what}" style="${px_({ x, y, w, h })};cursor:${cursor}-resize"></div>`); };
    strip("padding-top", b.x, b.y, b.w, pt, "ns"); strip("padding-bottom", b.x, b.y + b.h - pb, b.w, pb, "ns");
    strip("padding-left", b.x, b.y + pt, pl, b.h - pt - pb, "ew"); strip("padding-right", b.x + b.w - pr, b.y + pt, pr, b.h - pt - pb, "ew");
    const way = across(one.node), flow = [...one.node.children].filter((child) => isLayer(child) && !free(child)).map((child) => box(frame, child)).filter((each) => each.w && each.h);
    if (way === "row" || way === "column") for (let n = 1; n < flow.length; n += 1) {
      const [a, c] = [flow[n - 1], flow[n]];
      if (way === "row" && c.x > a.x + a.w) strip("gap-row", a.x + a.w, b.y + pt, c.x - a.x - a.w, b.h - pt - pb, "ew");
      if (way === "column" && c.y > a.y + a.h) strip("gap-column", b.x + pl, a.y + a.h, b.w - pl - pr, c.y - a.y - a.h, "ns");
    }
    return out.join("");
  };
  const distances = (a, b) => {
    const out = [];
    const bar = (x, y, w, h, n) => { if (n < 1) return; out.push(`<div class="guide" style="left:${x * view.z + view.x}px;top:${y * view.z + view.y}px;width:${Math.max(1, w * view.z)}px;height:${Math.max(1, h * view.z)}px"></div><div class="tag far" style="left:${(x + w / 2) * view.z + view.x}px;top:${(y + h / 2) * view.z + view.y - 9}px">${Math.round(n)}</div>`); };
    const inside = b.x <= a.x && b.y <= a.y && b.x + b.w >= a.x + a.w && b.y + b.h >= a.y + a.h;
    const cx = a.x + a.w / 2, cy = a.y + a.h / 2;
    if (inside) { bar(b.x, cy, a.x - b.x, 0, a.x - b.x); bar(a.x + a.w, cy, b.x + b.w - a.x - a.w, 0, b.x + b.w - a.x - a.w); bar(cx, b.y, 0, a.y - b.y, a.y - b.y); bar(cx, a.y + a.h, 0, b.y + b.h - a.y - a.h, b.y + b.h - a.y - a.h); return out.join(""); }
    if (b.x >= a.x + a.w) bar(a.x + a.w, cy, b.x - a.x - a.w, 0, b.x - a.x - a.w); else if (b.x + b.w <= a.x) bar(b.x + b.w, cy, a.x - b.x - b.w, 0, a.x - b.x - b.w);
    if (b.y >= a.y + a.h) bar(cx, a.y + a.h, 0, b.y - a.y - a.h, b.y - a.y - a.h); else if (b.y + b.h <= a.y) bar(cx, b.y + b.h, 0, a.y - b.y - b.h, a.y - b.y - b.h);
    return out.join("");
  };

  // ── Selecting ─────────────────────────────────────────────────────────────

  const under = (x, y) => {
    const p = inWorld(x, y);
    const frame = [...frames.values()].reverse().find((one) => p.x >= one.x && p.x <= one.x + one.wide && p.y >= one.y && p.y <= one.y + one.tall);
    if (!frame?.doc) return null;
    let node = frame.doc.elementFromPoint(p.x - frame.x, p.y - frame.y);
    while (node && !isLayer(node)) node = node.parentElement;
    return { frame, node, x: p.x - frame.x, y: p.y - frame.y };
  };
  /** The layer you mean: whole groups first, deeper ones once you are inside, any with ⌘. */
  const hit = (x, y, deep) => {
    const found = under(x, y);
    if (!found) return null;
    const { frame } = found;
    const none = { screen: frame.id, width: frame.width, node: null };
    const root = rootOf(frame);
    if (!found.node || found.node === root || found.node === frame.doc.body || !root.contains(found.node)) return none;
    const chain = [];
    for (let up = found.node; up && up !== root; up = up.parentElement) chain.unshift(up);
    const leaf = chain.findIndex((node, n) => n < chain.length - 1 && (isText(node) && chain[n + 1].tagName.toLowerCase() !== "svg"));
    if (leaf >= 0) chain.length = leaf + 1;
    let node = chain[0];
    if (deep) node = chain[chain.length - 1];
    else for (const one of picked) if (one.node && frameOf(one) === frame) { const level = chain.findIndex((each) => each.parentElement === one.node.parentElement); if (level >= 0) { node = chain[level]; break; } if (one.node.parentElement !== root) for (let up = one.node.parentElement; up && up !== root; up = up.parentElement) { const inUp = chain.indexOf(up); if (inUp >= 0 && chain[inUp + 1]) { node = chain[inUp + 1]; break; } } }
    return { screen: frame.id, width: frame.width, node };
  };
  const pick = (list) => { picked = list; if (!list.some((one) => one.node)) how = { all: "", state: "" }; else if (how.all && !list.some((one) => real(one)?.classList.contains(how.all))) how.all = ""; tell(); draw(); };

  // ── Taking hold of things ─────────────────────────────────────────────────

  const snapTo = (b, others) => {
    const near = 5 / view.z, out = { dx: 0, dy: 0 };
    guides = [];
    for (const [axis, size, cross, wide] of [["x", "w", "y", "h"], ["y", "h", "x", "w"]]) {
      let best = null;
      for (const o of others) for (const mine of [0, 0.5, 1]) for (const theirs of [0, 0.5, 1]) {
        const d = o[axis] + o[size] * theirs - (b[axis] + b[size] * mine);
        if (Math.abs(d) <= near && (!best || Math.abs(d) < Math.abs(best.d))) best = { d, o, at: o[axis] + o[size] * theirs };
      }
      if (!best) continue;
      out[`d${axis}`] = best.d;
      const from = Math.min(b[cross], best.o[cross]), to = Math.max(b[cross] + b[wide], best.o[cross] + best.o[wide]);
      guides.push(axis === "x" ? { x: best.at, y: from, w: 0, h: to - from } : { x: from, y: best.at, w: to - from, h: 0 });
    }
    return out;
  };

  /** Where something dropped here would stand in the flow. */
  const dropAt = (frame, x, y, moving, deep) => {
    let node = frame.doc.elementFromPoint(x, y);
    while (node && (!isBox(node) || moving.some((one) => one === node || one.contains(node)))) node = node.parentElement;
    if (!node || node.tagName === "HTML") node = rootOf(frame);
    if (!node) return null;
    // Neighbours of the same kind trade places, and the edge of any other means
    // beside it; its middle, or ⌘, means inside it.
    const home = moving[0]?.parentElement;
    for (let up_ = deep ? null : node; up_ && home?.contains(up_) && up_ !== home; up_ = up_.parentElement) {
      if (up_.parentElement !== home) continue;
      const r = up_.getBoundingClientRect(), along = across(home) === "row" || across(home) === "grid" ? (x - r.left) / r.width : (y - r.top) / r.height;
      const alike = up_.tagName === moving[0].tagName && [...up_.classList].some((name) => moving[0].classList.contains(name));
      if (alike || along < 0.25 || along > 0.75) node = home;
      break;
    }
    const flow = [...node.children].filter((child) => isLayer(child) && !free(child) && !moving.includes(child));
    const way = across(node), sideways = way === "row" || way === "grid";
    const b = box(frame, node);
    let before = null, mark = null;
    for (const child of flow) {
      const c = child.getBoundingClientRect();
      if (sideways ? y < c.bottom && x < c.left + c.width / 2 : y < c.top + c.height / 2) { before = child; mark = sideways ? { x: frame.x + c.left - 3, y: frame.y + c.top, w: 0, h: c.height } : { x: frame.x + c.left, y: frame.y + c.top - 3, w: c.width, h: 0 }; break; }
    }
    if (!before) {
      const last = flow[flow.length - 1]?.getBoundingClientRect();
      const style = getStyle(node);
      mark = !last ? { x: b.x + px(style.paddingLeft), y: b.y + px(style.paddingTop), w: sideways ? 0 : Math.max(24, b.w - px(style.paddingLeft) - px(style.paddingRight)), h: sideways ? 24 : 0 } : sideways ? { x: frame.x + last.right + 3, y: frame.y + last.top, w: 0, h: last.height } : { x: frame.x + last.left, y: frame.y + last.bottom + 3, w: last.width, h: 0 };
    }
    return { parent: node, before, mark };
  };

  /** The rules an element needs that only its own screen has. */
  const needs = (node, screen) => {
    const out = [];
    for (const one of Css.rules(parsed(part(screen).own))) {
      const plain = Css.split(one.node.rule, ",").map((each) => Css.state(each)[0]).join(",");
      if (matches(node, plain) || (() => { try { return node.querySelector(plain); } catch { return false; } })()) out.push(one.at ? { at: one.at, nodes: [one.node] } : one.node);
    }
    return Css.write(out);
  };
  const bring = (screen, text) => {
    if (!text) return;
    const { own, body } = part(screen);
    const mine = Css.parse(own), had = new Set(Css.rules(mine).map((one) => one.at + one.node.rule));
    for (const one of Css.rules(Css.parse(text))) if (!had.has(one.at + one.node.rule)) (one.at ? block(mine, one.at) : mine).push(one.node);
    screen.html = whole(Css.write(mine), body);
  };
  const tidy = (node) => { for (const one of [node, ...node.querySelectorAll("*")]) { one.removeAttribute("contenteditable"); one.removeAttribute("spellcheck"); if (!one.getAttribute("style")) one.removeAttribute("style"); if (!one.getAttribute("class")) one.removeAttribute("class"); } return node; };
  const nodes = () => picked.map((one) => ({ ...one, real: real(one) })).filter((one) => one.real && !locked(one.real) && one.real !== rootOf(base(one.screen)));

  const place = (items, id, parent, before, words) => {
    const screen = byScreen(id), frame = base(id), put = [];
    for (const { real: node, screen: from } of items) {
      if (from !== id) bring(screen, needs(node, byScreen(from)));
      const put_ = node.ownerDocument === frame.doc ? node : frame.doc.adoptNode(node);
      parent.insertBefore(put_, before);
      put.push(put_);
      note(screen.name, put_, "position", "", `${words || "moved"} in ${nameOf(parent)}${before ? `, before ${nameOf(before)}` : ", last"}`);
    }
    for (const from of new Set([...items.map((one) => one.screen), id])) read(from);
    for (const each of frames.values()) fill(each);
    pick(put.map((node) => ({ screen: id, width: null, node })));
  };

  let g = null, space = false;
  const cursor = () => { ground.style.cursor = g?.kind === "pan" ? "grabbing" : space || tool === "hand" ? "grab" : tool === "select" ? "default" : "crosshair"; };

  ground.addEventListener("pointerdown", (event) => {
    if (event.button === 2 || playing) return;
    if (typing) finish();
    ground.focus({ preventScroll: true });
    ground.setPointerCapture(event.pointerId);
    const p = { x: event.clientX, y: event.clientY, sx: event.clientX, sy: event.clientY };
    const what = event.target.dataset?.do;
    if (event.button === 1 || space || tool === "hand") { g = { kind: "pan", ...p, view }; return cursor(); }
    if (tool !== "select") { g = { kind: "draw", ...p, from: inWorld(p.x, p.y) }; return; }
    if (what === "screen") {
      const one = { screen: event.target.dataset.screen, width: Number(event.target.dataset.width) || null, node: null };
      if (!picked.some((each) => same(each, one))) pick(event.shiftKey ? [...picked.filter((each) => !each.node), one] : [one]);
      const moving = new Set(picked.map((each) => each.screen));
      g = { kind: "screens", ...p, from: new Map(screens.filter((screen) => moving.has(screen.id)).map((screen) => [screen.id, { x: screen.x, y: screen.y }])) };
      return;
    }
    if (what === "size") {
      const one = picked[0], b = box(frameOf(one), one.node);
      g = { kind: "size", ...p, edge: event.target.dataset.edge, one, b, left: one.node?.offsetLeft, top: one.node?.offsetTop, ratio: b.w / b.h };
      return;
    }
    if (what === "round") { g = { kind: "round", ...p, start: px(getStyle(picked[0].node).borderTopLeftRadius) }; return; }
    if (what?.startsWith("padding") || what?.startsWith("gap")) { const style = getStyle(picked[0].node); g = { kind: "space", ...p, what, start: what.startsWith("gap") ? px(style.rowGap) : px(style.getPropertyValue(what)) }; return; }
    const found = hit(p.x, p.y, event.metaKey || event.ctrlKey);
    if (!found) { if (!event.shiftKey) pick([]); g = { kind: "marquee", ...p, from: inWorld(p.x, p.y), had: event.shiftKey ? picked : [] }; return; }
    // Pressing inside what is selected keeps it, so it can be dragged.
    const w = inWorld(p.x, p.y);
    const inside = !event.metaKey && !event.shiftKey && picked.some((one) => { if (!one.node || !frameOf(one)) return false; const b = box(frameOf(one), one.node); return w.x >= b.x && w.x <= b.x + b.w && w.y >= b.y && w.y <= b.y + b.h; });
    if (event.shiftKey) pick(picked.some((one) => same(one, found)) ? picked.filter((one) => !same(one, found)) : [...picked.filter((one) => !!one.node === !!found.node), found]);
    else if (!inside) pick([found]);
    g = { kind: found.node || inside ? "press" : "marquee", ...p, found, from: w, had: [], alone: inside ? found : null };
  });

  ground.addEventListener("pointermove", (event) => {
    alt = event.altKey;
    const x = event.clientX, y = event.clientY;
    if (!g) {
      if (playing || typing || tool !== "select" || space) return;
      const next = event.target.dataset?.do === "screen" ? { screen: event.target.dataset.screen, width: Number(event.target.dataset.width) || null, node: null } : hit(x, y, event.metaKey || event.ctrlKey);
      if (!same(next, hover) || alt) { hover = next; draw(); }
      return;
    }
    const dx = (x - g.x) / view.z, dy = (y - g.y) / view.z;
    if (g.kind === "pan") return move({ ...g.view, x: g.view.x + x - g.x, y: g.view.y + y - g.y });
    if (!g.moved && Math.hypot(x - g.x, y - g.y) < SLOP) return;
    g.moved = true;
    if (g.kind === "press") {
      const items = nodes();
      if (!items.length) { g = { ...g, kind: "marquee" }; return; }
      if (event.altKey) { duplicate(false); g.copied = true; }
      const now_ = nodes();
      g = { ...g, kind: now_.every((one) => free(one.real)) ? "free" : "flow", items: now_, starts: now_.map((one) => ({ left: one.real.offsetLeft, top: one.real.offsetTop, b: box(base(one.screen), one.real) })) };
    }
    if (g.kind === "screens") {
      const first = [...g.from.keys()][0], screen = byScreen(first), start = g.from.get(first);
      const s = snapTo({ x: start.x + dx, y: start.y + dy, w: screen.width, h: screen.height }, screens.filter((one) => !g.from.has(one.id)).map((one) => ({ x: one.x, y: one.y, w: one.width, h: one.height })));
      for (const [id, from] of g.from) { const one = byScreen(id); one.x = Math.round(from.x + dx + s.dx); one.y = Math.round(from.y + dy + s.dy); for (const width of widths(one)) settle(frames.get(key(id, width))); }
      draw();
    } else if (g.kind === "free") {
      const one = g.items[0], start = g.starts[0], frame = base(one.screen);
      const siblings = [one.real.parentElement, ...one.real.parentElement.children].filter((each) => isLayer(each) && !g.items.some((item) => item.real === each)).map((each) => box(frame, each));
      const s = event.metaKey ? { dx: 0, dy: 0 } : snapTo({ ...start.b, x: start.b.x + dx, y: start.b.y + dy }, siblings);
      g.items.forEach((item, n) => { item.real.style.left = `${Math.round(g.starts[n].left + dx + s.dx)}px`; item.real.style.top = `${Math.round(g.starts[n].top + dy + s.dy)}px`; item.real.style.right = item.real.style.bottom = "auto"; });
      draw();
    } else if (g.kind === "flow") {
      const found = under(x, y);
      const frame = found && base(found.frame.id);
      for (const item of g.items) item.real.style.opacity = "0.35";
      g.spot = frame && !found.frame.width ? { id: frame.id, ...dropAt(frame, found.x, found.y, g.items.map((item) => item.real), event.metaKey || event.ctrlKey) } : null;
      line = g.spot?.mark || null;
      draw();
    } else if (g.kind === "size") {
      const { edge, b, one } = g;
      let w = b.w + (edge.includes("e") ? dx : edge.includes("w") ? -dx : 0), h = b.h + (edge.includes("s") ? dy : edge.includes("n") ? -dy : 0);
      if (event.shiftKey && edge.length === 2) h = w / g.ratio;
      w = Math.max(1, Math.round(w)); h = Math.max(1, Math.round(h));
      if (!one.node) {
        const screen = byScreen(one.screen);
        if (/e/.test(edge)) screen.width = Math.max(80, w);
        if (/s/.test(edge)) screen.height = Math.max(80, h);
        for (const width of widths(screen)) settle(frames.get(key(screen.id, width)));
      } else {
        const node = real(one);
        if (/[ew]/.test(edge) || (event.shiftKey && edge.length === 2)) { node.style.width = `${w}px`; node.style.flex = "none"; if (/w/.test(edge)) node.style.left = `${Math.round(g.left + b.w - w)}px`; }
        if (/[ns]/.test(edge)) { node.style.height = `${h}px`; if (/n/.test(edge)) node.style.top = `${Math.round(g.top + b.h - h)}px`; }
      }
      draw();
    } else if (g.kind === "round") {
      g.value = Math.max(0, Math.round(g.start + (dx + dy) / 2));
      change({ "border-radius": `${g.value}px` }, {}, "round");
    } else if (g.kind === "space") {
      const by = { "padding-top": dy, "padding-bottom": -dy, "padding-left": dx, "padding-right": -dx, "gap-row": dx, "gap-column": dy }[g.what];
      const value = `${Math.max(0, Math.round((g.start + by) / (event.shiftKey ? 4 : 1)) * (event.shiftKey ? 4 : 1))}px`;
      const other = { "padding-top": "padding-bottom", "padding-bottom": "padding-top", "padding-left": "padding-right", "padding-right": "padding-left" }[g.what];
      change(g.what.startsWith("gap") ? { gap: value } : { [g.what]: value, ...(event.altKey ? { [other]: value } : {}) }, {}, g.what);
    } else if (g.kind === "marquee" || g.kind === "draw") {
      const to = inWorld(x, y);
      const b = { x: Math.min(g.from.x, to.x), y: Math.min(g.from.y, to.y), w: Math.abs(to.x - g.from.x), h: Math.abs(to.y - g.from.y) };
      if (g.kind === "draw") { drawnBox = b; return draw(); }
      marquee = b;
      const touches = (o) => o.x < b.x + b.w && o.x + o.w > b.x && o.y < b.y + b.h && o.y + o.h > b.y;
      const holds = (o) => o.x >= b.x && o.x + o.w <= b.x + b.w && o.y >= b.y && o.y + o.h <= b.y + b.h;
      const found = [];
      for (const frame of frames.values()) {
        const whole_ = box(frame, null);
        if (!frame.doc || !touches(whole_)) continue;
        if (holds(whole_)) { found.push({ screen: frame.id, width: frame.width, node: null }); continue; }
        const root = rootOf(frame);
        const inside = kids(root).filter((node) => touches(box(frame, node)));
        // Drawn within one group, it picks what is in that group.
        const list = inside.length === 1 && !holds(box(frame, inside[0])) && isBox(inside[0]) ? kids(inside[0]).filter((node) => touches(box(frame, node))) : inside;
        found.push(...list.map((node) => ({ screen: frame.id, width: frame.width, node })));
      }
      const layered = found.some((one) => one.node);
      picked = [...g.had, ...found.filter((one) => !!one.node === layered)];
      tell(); draw();
    }
  });

  const up = (event) => {
    const was = g;
    g = null; line = null; guides = []; marquee = null; drawnBox = null;
    cursor(); draw();
    if (!was || was.kind === "pan") return;
    if (!was.moved) { if (was.kind === "draw") return put(was.from, null); if (was.alone && event.type === "pointerup") pick([was.alone]); return; }
    if (was.kind === "screens") return keep();
    if (was.kind === "draw") { const to = inWorld(event.clientX, event.clientY); return put({ x: Math.min(was.from.x, to.x), y: Math.min(was.from.y, to.y) }, { w: Math.abs(to.x - was.from.x), h: Math.abs(to.y - was.from.y) }); }
    if (was.kind === "size" && !was.one.node) return keep();
    if (was.kind === "size" || was.kind === "free") {
      // Dragged with quick inline values; written down as a rule now.
      const NAMES = ["left", "top", "right", "bottom", "width", "height", "flex"];
      const taken_ = new Map((was.items || [{ real: real(was.one) }]).map(({ real: node }) => { const set = {}; for (const name of NAMES) { const value = node.style.getPropertyValue(name); if (value && !(value === "auto" && /right|bottom/.test(name) && getStyle(node).position === "static")) set[name] = value; } for (const name of NAMES) node.style.removeProperty(name); if ("flex" in set) { set.flex = "none"; if (across(node.parentElement) === "block") delete set.flex; } return [node, set]; }));
      return change((node) => taken_.get(node) || {}, { all: "", state: "" });
    }
    if (was.kind === "flow") {
      for (const item of was.items) { item.real.style.removeProperty("opacity"); if (!item.real.getAttribute("style")) item.real.removeAttribute("style"); }
      if (was.spot?.parent) { place(was.items, was.spot.id, was.spot.parent, was.spot.before); keep(); }
    }
  };
  ground.addEventListener("pointerup", up);
  ground.addEventListener("pointercancel", up);
  ground.addEventListener("pointerleave", () => { if (!g) { hover = null; draw(); } });
  ground.addEventListener("dblclick", (event) => {
    if (tool !== "select" || playing) return;
    if (event.target.dataset?.do === "screen") return post({ type: "rename", id: event.target.dataset.screen });
    const one = picked[0], found = under(event.clientX, event.clientY);
    if (!one?.node || !found?.node) return;
    if (isText(real(one))) return type(one);
    const chain = [];
    for (let up_ = found.node; up_ && up_ !== one.node; up_ = up_.parentElement) chain.unshift(up_);
    if (chain[0]) pick([{ ...one, node: chain[0] }]);
  });
  ground.addEventListener("contextmenu", (event) => {
    event.preventDefault();
    if (playing || typing) return;
    const found = hit(event.clientX, event.clientY, event.metaKey);
    if (found && !picked.some((one) => same(one, found) || (one.node && one.node.contains(found.node)))) pick([found]);
    setTimeout(() => post({ type: "menu", x: event.clientX, y: event.clientY, screen: !!found && !picked[0]?.node, layer: !!picked[0]?.node }), 0);
  });
  ground.addEventListener("wheel", (event) => {
    if (playing) return;
    event.preventDefault();
    if (event.ctrlKey || event.metaKey) zoomAt(event.clientX, event.clientY, view.z * Math.exp(-event.deltaY * (event.deltaMode ? 0.05 : 0.008)));
    else move({ ...view, x: view.x - (event.shiftKey && !event.deltaX ? event.deltaY : event.deltaX), y: view.y - (event.shiftKey && !event.deltaX ? 0 : event.deltaY) });
  }, { passive: false });
  // WebKit tells of a pinch in its own way.
  let pinch = 1;
  ground.addEventListener("gesturestart", (event) => { event.preventDefault(); pinch = view.z; }, { passive: false });
  ground.addEventListener("gesturechange", (event) => { event.preventDefault(); if (!playing) zoomAt(event.clientX, event.clientY, pinch * event.scale); }, { passive: false });

  // ── Making things ─────────────────────────────────────────────────────────

  const nextTo = (from = screens) => (from.length ? { x: Math.max(...from.map((screen) => screen.x + extent(screen))) + GAP, y: Math.min(...from.map((screen) => screen.y)) } : { x: 0, y: 0 });
  const uuid = () => crypto.randomUUID?.() || `s${Date.now().toString(36)}${Math.random().toString(36).slice(2, 8)}`;
  const uncalled = (name) => { let out = name; for (let n = 2; screens.some((screen) => screen.name.toLowerCase() === out.toLowerCase()); n += 1) out = `${name} ${n}`; return out; };
  const insert = (id, x, y, make) => {
    const frame = base(id), screen = byScreen(id);
    if (!frame?.doc) return null;
    const to = dropAt(frame, x - frame.x, y - frame.y, []);
    if (!to) return null;
    const node = make(frame.doc);
    to.parent.insertBefore(node, to.before);
    read(id);
    note(screen.name, node, "added", "", `new ${nameOf(node)} in ${nameOf(to.parent)}`);
    return { screen: id, width: null, node };
  };
  const put = (from, size) => {
    const with_ = tool;
    K.tool("select");
    const found = [...frames.values()].reverse().find((one) => !one.width && from.x >= one.x && from.x <= one.x + one.wide && from.y >= one.y && from.y <= one.y + one.tall);
    if (with_ === "screen") {
      const at_ = size ? from : found ? nextTo() : from;
      const screen = { id: uuid(), name: uncalled("Screen"), x: Math.round(at_.x), y: Math.round(at_.y), width: size ? Math.max(80, Math.round(size.w)) : 390, height: size ? Math.max(80, Math.round(size.h)) : 844, html: `<style>\n.page { display: flex; flex-direction: column; gap: 16px; padding: 24px }\n</style>\n<main class="page"></main>` };
      screens.push(screen);
      show(); pick([{ screen: screen.id, width: null, node: null }]);
      return keep();
    }
    const id = found?.id;
    if (!id) return;
    const made = insert(id, from.x, from.y, (doc) => { const node = doc.createElement(with_ === "text" ? "p" : "div"); if (with_ === "text") node.textContent = "Text"; return node; });
    if (!made) return;
    pick([made]);
    change(with_ === "text" ? { margin: "0", "font-size": "16px", "line-height": "1.5", ...(size ? { width: `${Math.round(size.w)}px` } : {}) } : { width: `${Math.max(4, Math.round(size?.w || 120))}px`, height: `${Math.max(4, Math.round(size?.h || 80))}px`, background: css.includes("--muted") ? "var(--muted)" : "#e5e5e5", "border-radius": css.includes("--radius") ? "var(--radius)" : "10px", "flex-shrink": "0" }, { all: "", state: "" });
    if (with_ === "text") type(picked[0]);
  };

  const type = (one) => {
    const node = real(one);
    if (!node || locked(node)) return;
    const frame = base(one.screen), doc = frame.doc, before = node.innerHTML;
    pick([{ ...one, width: null, node }]);
    typing = { node, one, frame, before };
    frame.el.style.pointerEvents = "auto";
    node.contentEditable = "true"; node.spellcheck = false; node.style.outline = "none";
    frame.el.contentWindow.focus();
    node.focus();
    const range = doc.createRange();
    range.selectNodeContents(node);
    const chosen = doc.getSelection();
    chosen.removeAllRanges(); chosen.addRange(range);
    tell(); draw();
  };
  const finish = () => {
    if (!typing) return;
    const { node, one, frame, before } = typing;
    typing = null;
    node.style.removeProperty("outline"); tidy(node);
    frame.el.style.pointerEvents = "none";
    frame.doc.getSelection()?.removeAllRanges();
    if (node.innerHTML !== before) {
      const words = (html) => html.replace(/<[^>]+>/g, " ").replace(/\s+/g, " ").trim();
      read(one.screen);
      note(byScreen(one.screen).name, node, "text", words(before), words(node.innerHTML));
      keep();
    }
    window.focus(); ground.focus({ preventScroll: true });
    tell(); draw();
  };
  /** What a page in a frame tells: only while you type in it, or play it. */
  const listen = (frame) => {
    frame.doc.addEventListener("keydown", (event) => {
      if (playing && event.key === "Escape") return K.play(null);
      if (!typing) return;
      event.stopPropagation();
      if (event.key === "Escape" || (event.key === "Enter" && !event.shiftKey)) { event.preventDefault(); finish(); }
      else if (event.key === "Enter") { event.preventDefault(); frame.doc.execCommand("insertLineBreak"); }
    });
    frame.doc.addEventListener("paste", (event) => { event.preventDefault(); frame.doc.execCommand("insertText", false, event.clipboardData?.getData("text/plain") || ""); });
    frame.doc.addEventListener("focusout", () => setTimeout(() => { if (typing && typing.frame === frame && frame.doc.activeElement !== typing.node) finish(); }, 0));
    frame.doc.addEventListener("click", (event) => {
      if (!playing) return;
      const link = event.target.closest?.("a,form button");
      if (link) event.preventDefault();
      const to = event.target.closest?.("[data-go]")?.getAttribute("data-go");
      const next = to && screens.find((screen) => screen.name.toLowerCase() === to.toLowerCase());
      if (next) K.play(next.id);
    });
    frame.doc.addEventListener("submit", (event) => event.preventDefault());
  };

  const remove = () => {
    const items = nodes();
    if (items.length) {
      for (const { real: node, screen } of items) { note(byScreen(screen).name, node, "removed", "there", "gone"); node.remove(); }
      for (const id of new Set(items.map((one) => one.screen))) { read(id); prune(id); }
      pick([]);
    } else if (picked.length && !picked[0].node) {
      for (const one of picked) { const screen = byScreen(one.screen); if (one.width) screen.also = screen.also.filter((width) => width !== one.width); else screens = screens.filter((each) => each !== screen); }
      picked = []; show(); tell();
    } else return;
    keep();
  };
  const duplicate = (saved = true) => {
    const items = nodes();
    if (items.length) {
      const made = items.map(({ real: node, screen }) => { const copy = node.cloneNode(true); copy.removeAttribute("id"); node.after(copy); return { screen, width: null, node: copy }; });
      for (const id of new Set(items.map((one) => one.screen))) read(id);
      made.forEach((one) => note(byScreen(one.screen).name, one.node, "added", "", "a copy, right after the first"));
      pick(made);
    } else {
      const copies = picked.filter((one) => !one.node && !one.width).map((one) => byScreen(one.screen)).map((screen) => ({ ...screen, id: uuid(), name: uncalled(screen.name), x: screen.x, y: screen.y + (base(screen.id)?.tall || screen.height) + GAP }));
      if (!copies.length) return;
      screens.push(...copies); show();
      pick(copies.map((screen) => ({ screen: screen.id, width: null, node: null })));
    }
    if (saved) keep();
  };
  const group = () => {
    const items = nodes();
    if (!items.length) return;
    const parent = items[0].real.parentElement, id = items[0].screen;
    const list = [...parent.children].filter((node) => items.some((one) => one.real === node));
    if (!list.length) return;
    const boxes = list.map((node) => node.getBoundingClientRect());
    const row = list.length > 1 && boxes.slice(1).every((b, n) => b.left >= boxes[n].left + boxes[n].width - 1);
    const spaces_ = boxes.slice(1).map((b, n) => Math.round(row ? b.left - boxes[n].right : b.top - boxes[n].bottom)).filter((n) => n >= 0).sort((a, b) => a - b);
    const made = parent.ownerDocument.createElement("div");
    made.className = taken("group") ? fresh(Object.assign(parent.ownerDocument.createElement("div"), { className: "group" })) : "group";
    made_.add(made.className);
    parent.insertBefore(made, list[0]);
    made.append(...list);
    read(id);
    pick([{ screen: id, width: null, node: made }]);
    change({ display: "flex", "flex-direction": row ? "row" : "column", ...(row ? { "align-items": "center" } : {}), gap: `${spaces_[Math.floor(spaces_.length / 2)] ?? 12}px` }, { all: "", state: "" });
  };
  const ungroup = () => {
    const out = [];
    for (const { real: node, screen } of nodes()) if (isBox(node)) { const inner = [...node.children]; note(byScreen(screen).name, node, "ungrouped", "a group", "its layers stand on their own"); node.replaceWith(...inner); out.push(...inner.filter(isLayer).map((each) => ({ screen, width: null, node: each }))); read(screen); prune(screen); }
    if (out.length) { pick(out); keep(); }
  };
  const shift = (by) => {
    const items = nodes();
    if (items.length !== 1) return;
    const { real: node, screen } = items[0];
    const to = by < 0 ? node.previousElementSibling : node.nextElementSibling;
    if (!to) return;
    by < 0 ? to.before(node) : to.after(node);
    read(screen); note(byScreen(screen).name, node, "position", "", `${by < 0 ? "before" : "after"} ${nameOf(to)}`); keep("shift"); tell(); draw();
  };
  const nudge = (dx, dy) => {
    if (picked.length && !picked[0].node) { for (const one of picked) { const screen = byScreen(one.screen); screen.x += dx; screen.y += dy; for (const width of widths(screen)) settle(frames.get(key(screen.id, width))); } keep("nudge"); return draw(); }
    const items = nodes();
    if (!items.length) return;
    if (items.every((one) => free(one.real))) return change((node) => ({ left: `${node.offsetLeft + dx}px`, top: `${node.offsetTop + dy}px` }), { all: "", state: "" }, "nudge");
    // In the flow, an arrow moves it past its neighbour.
    const way = across(items[0].real.parentElement);
    if (way === "row" || way === "grid" ? dx : dy) shift(Math.sign(way === "row" || way === "grid" ? dx : dy));
  };
  const copy = () => {
    const items = nodes();
    clip = items.map(({ real: node, screen }) => ({ html: tidy(node.cloneNode(true)).outerHTML, css: needs(node, byScreen(screen)) }));
    if (!clip.length && picked[0]) clip = picked.map((one) => ({ screen: { ...byScreen(one.screen) } }));
    if (clip.length) post({ type: "copied", text: clip.map((one) => (one.screen ? one.screen.html : whole(one.css, one.html))).join("\n") });
  };
  const paste = (given_) => {
    const list = given_ || clip;
    if (!list.length) return;
    if (list[0].screen) {
      const made = list.map(({ screen }) => ({ ...screen, id: uuid(), name: uncalled(screen.name), ...nextTo() }));
      screens.push(...made); show(); pick(made.map((screen) => ({ screen: screen.id, width: null, node: null })));
      return keep();
    }
    const one = picked[0] || (screens[0] && { screen: screens[screens.length - 1].id, node: null });
    if (!one) return;
    const id = one.screen, frame = base(id), screen = byScreen(id), target = one.node ? real(one) : rootOf(frame);
    const into = one.node && !isBox(target) ? target.parentElement : target, before = one.node && !isBox(target) ? target.nextSibling : null;
    const made = [];
    for (const item of list) {
      bring(screen, item.css);
      const holder = frame.doc.createElement("div");
      holder.innerHTML = item.html;
      for (const node of [...holder.children]) { into.insertBefore(node, before); if (isLayer(node)) made.push(node); }
    }
    read(id); fill(frame);
    made.forEach((node) => note(screen.name, node, "added", "", `pasted in ${nameOf(into)}`));
    pick(made.map((node) => ({ screen: id, width: null, node }))); keep();
  };
  const LOOK = ["color", "background-color", "background-image", "border-top-width", "border-top-style", "border-top-color", "border-radius", "box-shadow", "opacity", "font-family", "font-size", "font-weight", "line-height", "letter-spacing", "padding-top", "padding-right", "padding-bottom", "padding-left"];
  const copyLook = () => {
    const one = picked[0];
    if (!one?.node) return;
    const rules = about(real(one), part(byScreen(one.screen)).own), style = getStyle(one.node), text = isText(one.node);
    look = {};
    for (const name of LOOK) { if (!text && /^(font|line|letter)/.test(name)) continue; const said = given(rules, real(one), name, one.node.ownerDocument.defaultView); look[name] = /^var\(/.test(said) ? said : style.getPropertyValue(name); }
  };

  const setSize = (side, mode, value) => change((node) => {
    const wide = side === "width", parent = across(node.parentElement), along = parent === (wide ? "row" : "column"), flex = parent === "row" || parent === "column";
    if (mode === "fixed") return { [side]: `${value ?? Math.round(node.getBoundingClientRect()[side])}px`, ...(along ? { flex: "none" } : {}) };
    if (mode === "fill") return along ? { flex: "1 1 0", [side]: "auto", [`min-${side}`]: "0" } : flex ? { "align-self": "stretch", [side]: "auto" } : { [side]: "100%" };
    return { [side]: wide ? "fit-content" : "auto", ...(along ? { flex: "none" } : flex ? { "align-self": "flex-start" } : {}) };
  }, {}, `${side}${mode}`);

  const align = (way) => {
    const items = nodes();
    if (!items.length) return;
    if (items.length === 1 || !items.every((one) => free(one.real))) {
      const parent = items[0].real.parentElement, along = across(parent), sideways = /left|center|right/.test(way);
      const to = { left: "flex-start", top: "flex-start", center: "center", middle: "center", right: "flex-end", bottom: "flex-end" }[way];
      // One layer moves in its own place; along the stack it is the stack that packs.
      if ((along === "row") !== sideways && along !== "block") return change({ "align-self": to }, { all: "", state: "" });
      if (along === "block") return change(way === "left" ? { "margin-left": "0", "margin-right": "auto" } : way === "right" ? { "margin-left": "auto", "margin-right": "0" } : { "margin-left": "auto", "margin-right": "auto" }, { all: "", state: "" });
      const held = picked;
      picked = [{ screen: items[0].screen, width: null, node: parent }];
      change({ "justify-content": to }, { all: "", state: "" });
      picked = held; tell(); return draw();
    }
    const boxes = items.map((one) => ({ node: one.real, l: one.real.offsetLeft, t: one.real.offsetTop, w: one.real.offsetWidth, h: one.real.offsetHeight }));
    const l = Math.min(...boxes.map((b) => b.l)), r = Math.max(...boxes.map((b) => b.l + b.w)), t = Math.min(...boxes.map((b) => b.t)), d = Math.max(...boxes.map((b) => b.t + b.h));
    change((node) => { const b = boxes.find((one) => one.node === node); return { left: { left: { left: `${l}px` }, center: { left: `${Math.round((l + r - b.w) / 2)}px` }, right: { left: `${r - b.w}px` } }, top: { top: { top: `${t}px` }, middle: { top: `${Math.round((t + d - b.h) / 2)}px` }, bottom: { top: `${d - b.h}px` } } }[/left|center|right/.test(way) ? "left" : "top"][way]; }, { all: "", state: "" });
  };

  // ── Keys ──────────────────────────────────────────────────────────────────

  const main = (event) => event.metaKey || event.ctrlKey;
  window.addEventListener("keydown", (event) => {
    alt = event.altKey;
    if (playing) { if (event.key === "Escape") K.play(null); return; }
    if (typing) return;
    const by = event.shiftKey ? 10 : 1, letter = event.key.toLowerCase();
    const run = (work) => { event.preventDefault(); work(); };
    if (event.code === "Space" && !main(event)) return run(() => { if (!space) { space = true; cursor(); } });
    if (event.key === "Alt") return draw();
    if (main(event)) {
      const does = { z: () => (event.shiftKey ? K.redo() : K.undo()), y: () => K.redo(), d: () => duplicate(), g: () => (event.shiftKey ? ungroup() : group()), a: () => K.all(), c: () => (event.altKey ? copyLook() : copy()), x: () => { copy(); remove(); }, v: () => (event.altKey ? K.pasteLook() : post({ type: "paste" })), h: () => event.shiftKey && K.mark("hidden"), l: () => event.shiftKey && K.mark("locked"), 0: () => K.zoom("one"), "=": () => K.zoom("in"), "+": () => K.zoom("in"), "-": () => K.zoom("out"), "[": () => shift(-1), "]": () => shift(1) }[letter];
      if (does) run(does);
      return;
    }
    if (event.shiftKey && event.code === "Digit1") return run(() => K.zoom("fit"));
    if (event.shiftKey && event.code === "Digit2") return run(() => K.zoom("selection"));
    if (event.shiftKey && letter === "a") return run(group);
    if (event.key.startsWith("Arrow")) return run(() => nudge({ ArrowLeft: -by, ArrowRight: by }[event.key] || 0, { ArrowUp: -by, ArrowDown: by }[event.key] || 0));
    if (event.key === "Backspace" || event.key === "Delete") return run(remove);
    if (event.key === "Escape") return run(() => { if (tool !== "select") return K.tool("select"); const one = picked[0]; if (!one) return; const root = rootOf(frameOf(one)); pick(!one.node ? [] : one.node.parentElement === root || one.node === root ? [{ ...one, node: null }] : [{ ...one, node: one.node.parentElement }]); });
    if (event.key === "Enter") return run(() => { const one = picked[0]; if (!one) return; const node = one.node || rootOf(frameOf(one)); if (one.node && isText(node)) return type(one); const inner = kids(node); if (inner[0]) pick([{ ...one, node: inner[0] }]); });
    if (event.key === "Tab") return run(() => { const one = picked[0]; if (!one) return; if (!one.node) { const at_ = screens.findIndex((screen) => screen.id === one.screen); const next = screens[(at_ + (event.shiftKey ? screens.length - 1 : 1)) % screens.length]; return pick([{ screen: next.id, width: null, node: null }]); } const all = kids(one.node.parentElement); pick([{ ...one, node: all[(all.indexOf(one.node) + (event.shiftKey ? all.length - 1 : 1)) % all.length] }]); });
    const tools = { v: "select", h: "hand", f: "screen", r: "box", t: "text" };
    if (tools[letter]) return run(() => K.tool(tools[letter]));
    if (letter === "i") return run(() => post({ type: "picture" }));
    if (letter === "p") return run(() => K.play(picked[0]?.screen || screens[0]?.id || null));
    if (/^[0-9]$/.test(event.key) && picked.some((one) => one.node)) run(() => change({ opacity: event.key === "0" ? "1" : String(Number(event.key) / 10) }, {}, "opacity"));
  });
  window.addEventListener("keyup", (event) => { alt = event.altKey; if (event.code === "Space") { space = false; cursor(); } if (event.key === "Alt") draw(); });
  window.addEventListener("blur", () => { space = false; alt = false; cursor(); });
  let sized = [0, 0];
  new ResizeObserver(() => { const { clientWidth: w, clientHeight: h } = ground; if (sized[0] && !playing) move({ ...view, x: view.x + (w - sized[0]) / 2, y: view.y + (h - sized[1]) / 2 }); else if (!sized[0] && screens.length) fit(everything()); sized = [w, h]; if (playing) K.play(playing); }).observe(ground);

  // ── What the app can ask for ──────────────────────────────────────────────

  const only = (one) => ({ screen: one.screen, width: one.width || null, node: one.node });
  const K = {
    load(design) {
      css = design.css || ""; screens = (design.screens || []).map((screen) => ({ ...screen })); edits = design.edits || [];
      picked = []; past = []; ahead = []; hover = null; open.clear();
      for (const frame of frames.values()) frame.el.remove();
      frames.clear();
      now = snap(); sent = { css, screens: new Map(screens.map((screen) => [screen.id, JSON.stringify(screen)])) };
      show(); if (ground.clientWidth) fit(everything()); tell(); toldTokens = ""; setTimeout(tokens, 60);
    },
    /** Screens an agent is drawing. Nothing is a step back until `done`. */
    draw(given_) {
      if (given_.css != null) css = given_.css;
      if (given_.gone?.length) { screens = screens.filter((screen) => !given_.gone.includes(screen.name)); picked = picked.filter((one) => byScreen(one.screen)); }
      drawing = given_.drawing || "";
      let added = false;
      for (const one of given_.screens || []) {
        const had = screens.find((screen) => screen.name.toLowerCase() === one.name.toLowerCase());
        if (had) Object.assign(had, { width: one.width || had.width, height: one.height || had.height, html: one.html });
        else {
          // Another try at a screen stands under it, a new one after the last.
          const first = one.of && screens.find((screen) => screen.name.toLowerCase() === one.of.toLowerCase());
          const family = first && screens.filter((screen) => screen === first || (screen.of || "").toLowerCase() === one.of.toLowerCase());
          screens.push({ id: uuid(), name: one.name, width: one.width || 390, height: one.height || 844, html: one.html, ...(first ? { of: first.name, x: Math.max(...family.slice(1).map((screen) => screen.x + extent(screen) + GAP), first.x), y: first.y + (base(first.id)?.tall || first.height) + GAP } : nextTo(screens.filter((screen) => !screen.of))) });
          added = true;
        }
      }
      show();
      if (added && !picked.length) fit(everything());
      if (given_.done) { keep(); draw(); } else { tell(); draw(); }
    },
    undo: () => go(past, ahead), redo: () => go(ahead, past),
    tool(name) { tool = name; cursor(); hover = null; draw(); post({ type: "tool", name }); },
    dark(on) { dark = on; for (const frame of frames.values()) fill(frame); tell(); draw(); toldTokens = ""; tokens(); },
    theme(on) { document.documentElement.classList.toggle("dark", on); },
    zoom(to) {
      const { clientWidth: w, clientHeight: h } = ground;
      if (to === "fit") return fit(everything());
      if (to === "selection") return fit(picked.length ? picked.map((one) => box(frameOf(one), one.node)) : everything(), 4);
      zoomAt(w / 2, h / 2, to === "one" ? 1 : to === "in" ? view.z * 1.25 : to === "out" ? view.z / 1.25 : Number(to) || 1);
    },
    all() { const one = picked[0]; pick(one?.node ? kids(one.node.parentElement).map((node) => ({ ...only(one), node })) : one ? kids(rootOf(frameOf(one))).map((node) => ({ ...only(one), node })) : screens.map((screen) => ({ screen: screen.id, width: null, node: null }))); },
    select(id, add) {
      const node = byId.get(id), screen = byScreen(id);
      const one = screen ? { screen: id, width: null, node: null } : node && { screen: [...frames.values()].find((frame) => frame.doc === node.ownerDocument)?.id, width: null, node };
      if (!one?.screen) return;
      pick(add ? [...picked.filter((each) => !!each.node === !!one.node && !same(each, one)), one] : [one]);
      const b = box(frameOf(one), one.node), at_ = { x: b.x * view.z + view.x, y: b.y * view.z + view.y };
      if (at_.x > ground.clientWidth - 24 || at_.y > ground.clientHeight - 24 || at_.x + b.w * view.z < 24 || at_.y + b.h * view.z < 24) fit([one.node ? b : box(frameOf(one), null)], Math.max(view.z, 0.5));
    },
    point(id) { const node = byId.get(id); hover = node ? { screen: [...frames.values()].find((frame) => frame.doc === node.ownerDocument)?.id, width: null, node } : null; draw(); },
    clear: () => pick([]),
    fold(id) { const name = byScreen(id) ? `-${id}` : id; open.has(name) ? open.delete(name) : open.add(name); layers(); },
    name(id, name) {
      const screen = byScreen(id), node = byId.get(id);
      if (!name.trim()) return;
      if (screen) { const was = screen.name; screen.name = screens.some((each) => each !== screen && each.name.toLowerCase() === name.trim().toLowerCase()) ? uncalled(name.trim()) : name.trim(); for (const each of screens) { if (each.of === was) each.of = screen.name; if (each.html.includes(`data-go="${was}"`)) each.html = each.html.replaceAll(`data-go="${was}"`, `data-go="${screen.name}"`); } show(); } else if (node) { node.dataset.name = name.trim(); read([...frames.values()].find((frame) => frame.doc === node.ownerDocument).id); }
      keep(); draw();
    },
    /** Hides or locks layers, or brings them back. */
    mark(what, id) {
      const list = id && byId.get(id) ? [byId.get(id)] : picked.map(real).filter(Boolean);
      const on = !list.every((node) => node.hasAttribute(`data-${what}`));
      for (const node of list) { node.toggleAttribute(`data-${what}`, on); const frame = [...frames.values()].find((each) => each.doc === node.ownerDocument); read(frame.id); if (what === "hidden") note(byScreen(frame.id).name, node, "hidden", on ? "shown" : "hidden", on ? "hidden" : "shown"); }
      if (list.length) { keep(); draw(); }
    },
    style: (set, group_ = "") => change(set, {}, group_), shadow: (n) => change({ "box-shadow": SHADOWS[n] }), size: setSize, align,
    /** Out of the flow, at the place it has now; or back in it. */
    free(on) {
      if (on) {
        const spots = new Map(nodes().map(({ real: node }) => { const r = node.getBoundingClientRect(), up_ = node.parentElement, o = up_.getBoundingClientRect(); return [node, { position: "absolute", left: `${Math.round(r.left - o.left - up_.clientLeft + up_.scrollLeft)}px`, top: `${Math.round(r.top - o.top - up_.clientTop + up_.scrollTop)}px`, margin: "0" }]; }));
        for (const { real: node, screen } of nodes()) if (getStyle(node.parentElement).position === "static") restyle(byScreen(screen), [node.parentElement], { position: "relative" });
        change((node) => spots.get(node) || {}, { all: "", state: "" });
      } else change({ position: "static", left: "auto", top: "auto" }, { all: "", state: "" });
    },
    how(next) { how = { ...how, ...next }; tell(); draw(); },
    /** Where a layer leads when the design is played. */
    goes(to) { for (const { real: node, screen } of nodes()) { to ? node.setAttribute("data-go", to) : node.removeAttribute("data-go"); read(screen); note(byScreen(screen).name, node, "goes to", "", to || "nothing"); } keep(); },
    screen(id, set) { const screen = byScreen(id); if (!screen) return; Object.assign(screen, set); show(); keep("screen"); },
    /** Shows a screen at another width too, live beside it. */
    also(id, width) { const screen = byScreen(id); if (!screen) return; const had = screen.also || [], was = extent(screen), tall = (one) => base(one.id)?.tall || one.height; screen.also = had.includes(width) ? had.filter((one) => one !== width) : [...had, width].sort((a, b) => b - a); for (const one of screens) if (one !== screen && one.x > screen.x && one.y < screen.y + tall(screen) && one.y + tall(one) > screen.y) one.x += extent(screen) - was; picked = picked.filter((one) => !one.width || screen.also.includes(one.width)); show(); keep(); setTimeout(() => fit(everything()), 80); },
    /** Keeps one of several tries: it takes the first one's place. */
    choose(id) { const one = byScreen(id), first = screens.find((screen) => screen.name === one?.of); if (!first) return; first.html = one.html; first.width = one.width; first.height = one.height; screens = screens.filter((screen) => screen.of !== first.name); picked = [{ screen: first.id, width: null, node: null }]; show(); keep(); fit(everything()); },
    remove, duplicate: () => duplicate(), group, ungroup, copy, cut() { copy(); remove(); }, paste: (list) => paste(list), copyLook, pasteLook: () => look && change(look, { all: "" }),
    type() { const one = picked[0]; if (one?.node && isText(real(one))) type(one); },
    token(name, value, night) {
      const ours = Css.parse(css), wanted = night ? ".dark" : ":root";
      let rule = Css.rules(ours).map((one) => one.node).filter((one) => (night ? /\.dark/ : /^(:root|html|\.page)$/).test(one.rule) && (Css.get(one, name) !== null)).pop() || Css.rules(ours).map((one) => one.node).find((one) => one.rule === wanted);
      if (!rule) { rule = { rule: wanted, set: [] }; ours.splice(night ? 1 : 0, 0, rule); }
      const had = Css.get(rule, name);
      Css.put(rule, name, value);
      css = Css.write(ours);
      const words = `${name}${night ? " in dark" : ""}`;
      const was = edits.find((one) => one.what === words);
      if (was) was.to = value ?? "removed"; else edits.push({ screen: "", layer: "Shared styles", selector: wanted, what: words, from: had ?? "", to: value ?? "removed", where: "" });
      for (const frame of frames.values()) fill(frame);
      keep(`token${name}`); draw();
    },
    picture(path, w, h, x, y) {
      const spot_ = x == null ? null : inWorld(x, y);
      const one = picked[0];
      if (one?.node && real(one).tagName === "IMG") { real(one).setAttribute("src", path); read(one.screen); note(byScreen(one.screen).name, real(one), "picture", "", path); return keep(); }
      const frame = spot_ ? [...frames.values()].find((each) => !each.width && spot_.x >= each.x && spot_.x <= each.x + each.wide && spot_.y >= each.y && spot_.y <= each.y + each.tall) : base(one?.screen || screens[screens.length - 1]?.id);
      if (!frame) return;
      const b = one?.node && !spot_ ? box(frame, real(one)) : null;
      const made = insert(frame.id, spot_?.x ?? (b ? b.x + b.w / 2 : frame.x + frame.wide / 2), spot_?.y ?? (b ? b.y + b.h - 1 : frame.y + frame.tall - 2), (doc) => Object.assign(doc.createElement("img"), { alt: "" }));
      if (!made) return;
      made.node.setAttribute("src", path);
      read(frame.id); pick([made]);
      const most = Math.min(w, frame.wide - 48);
      change({ width: `${Math.round(most)}px`, height: `${Math.round((most * h) / w)}px`, "object-fit": "cover" }, { all: "", state: "" });
    },
    play(id) {
      const was = playing;
      playing = id;
      document.documentElement.classList.toggle("play", !!id);
      if (!id) { for (const frame of frames.values()) { frame.el.style.display = ""; frame.el.style.pointerEvents = "none"; settle(frame); frame.doc?.defaultView.scrollTo(0, 0); } post({ type: "playing", name: "" }); ground.focus(); if (was) fit(everything()); return tell(); }
      const screen = byScreen(id), frame = base(id);
      for (const each of frames.values()) { each.el.style.display = each === frame ? "" : "none"; each.el.style.pointerEvents = each === frame ? "auto" : "none"; }
      settle(frame);
      over.innerHTML = "";
      const z = Math.min(1, (ground.clientWidth - 48) / screen.width, (ground.clientHeight - 48) / screen.height);
      move({ z, x: (ground.clientWidth - screen.width * z) / 2 - frame.x * z, y: (ground.clientHeight - screen.height * z) / 2 - frame.y * z });
      frame.el.contentWindow.focus();
      post({ type: "playing", name: screen.name });
    },
    /** What an agent is told about the selection: the layers as they are, and the rules behind them. */
    context() {
      const one = picked[0];
      if (!one) return null;
      const screen = byScreen(one.screen);
      if (!one.node) return { screen: screen.name, width: one.width, html: "" };
      return { screen: screen.name, width: one.width, html: picked.map((each) => tidy(real(each).cloneNode(true)).outerHTML).join("\n").slice(0, 12000), css: needs(real(one), screen).slice(0, 6000) };
    },
    busy: () => !!typing, typing: () => !!typing, finish,
    measured(id) { const frame = base(id); return frame?.doc ? measure(frame.doc) : []; },
    tall: (id) => base(id)?.tall || 0,
  };
  cursor();
  post({ type: "ready" });
  return K;
})();
window.K = K;

// Point at a page: Grab an element, Annotate it with a note, or Draw on it.
// Injected into the browser view by browser_view.rs. The page can't reach the
// app, so results leave by navigating to a kontinue-annotate:// link, which
// the app catches and blocks. KEY is new each time, so a page can't fake one.
((KEY, MODE) => {
  if (window.__kontinueTools) window.__kontinueTools.stop();

  const doc = document;
  const root = doc.documentElement;
  const el = (tag, className, props, ...children) => {
    const node = doc.createElement(tag);
    if (className) node.className = className;
    Object.assign(node, props || {});
    node.append(...children);
    return node;
  };
  const ICONS = {
    grab: "M12 3v4M12 17v4M3 12h4M17 12h4M12 16a4 4 0 1 0 0-8 4 4 0 0 0 0 8Z",
    annotate: "M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2ZM12 7v6M9 10h6",
    draw: "M12 20h9M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4Z",
    close: "M18 6 6 18M6 6l12 12",
    up: "M12 19V5M5 12l7-7 7 7",
    down: "M12 5v14M19 12l-7 7-7-7",
    plus: "M5 12h14M12 5v14",
    copy: "M9 9h10a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-8a2 2 0 0 1-2-2ZM5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1",
    undo: "M9 14 4 9l5-5M4 9h10a6 6 0 0 1 0 12h-3",
  };
  const icon = (name) => {
    const svg = doc.createElementNS("http://www.w3.org/2000/svg", "svg");
    svg.setAttribute("viewBox", "0 0 24 24");
    const path = doc.createElementNS("http://www.w3.org/2000/svg", "path");
    path.setAttribute("d", ICONS[name]);
    svg.append(path);
    return svg;
  };

  const host = el("div");
  host.style.cssText = "all:initial;position:fixed;inset:0;z-index:2147483647;pointer-events:none";
  const shadow = host.attachShadow({ mode: "closed" });
  const CSS_TEXT = `
    * { box-sizing: border-box; margin: 0; font: 500 12px/16px -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif; }
    svg { width: 14px; height: 14px; fill: none; stroke: currentColor; stroke-width: 1.8; stroke-linecap: round; stroke-linejoin: round; }
    button { all: unset; box-sizing: border-box; font: 500 12px/16px -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif; display: inline-flex; align-items: center; justify-content: center; gap: 6px; height: 28px; padding: 0 10px; border-radius: 10px; color: #a3a3a3; cursor: default; }
    button:hover { color: #fafafa; background: rgba(255,255,255,.08); }
    button:focus-visible { box-shadow: 0 0 0 2px #62aeff; }
    button.icon { width: 26px; height: 26px; padding: 0; border-radius: 8px; }
    button.on { color: #fafafa; background: rgba(255,255,255,.14); }
    button.primary { background: #fafafa; color: #0a0a0a; }
    button.primary:hover { background: #fff; color: #0a0a0a; }
    .panel { position: fixed; pointer-events: auto; background: #111; color: #fafafa; border: 1px solid rgba(255,255,255,.12); box-shadow: 0 12px 32px rgba(0,0,0,.4); }
    .bar { left: 50%; bottom: 16px; transform: translateX(-50%); display: flex; align-items: center; gap: 2px; padding: 4px; border-radius: 14px; }
    .rule { width: 1px; height: 16px; margin: 0 2px; background: rgba(255,255,255,.12); }
    .note { width: 300px; padding: 8px; border-radius: 16px; }
    .head { display: flex; align-items: center; gap: 1px; padding: 0 0 6px 4px; }
    .tag { flex: 1; min-width: 0; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; color: #a3a3a3; }
    .tag b { font-weight: 500; color: #fafafa; }
    textarea { all: unset; box-sizing: border-box; display: block; width: 100%; height: 76px; padding: 8px 10px; border-radius: 10px; border: 1px solid rgba(255,255,255,.12); background: #000; color: #fafafa; font: 400 13px/18px -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif; white-space: pre-wrap; overflow-wrap: anywhere; overflow-y: auto; cursor: text; }
    textarea:focus { border-color: rgba(255,255,255,.3); }
    textarea::placeholder { color: #737373; }
    .kinds { display: grid; grid-template-columns: 1fr 1fr; gap: 2px; margin-top: 6px; padding: 2px; border-radius: 10px; background: rgba(255,255,255,.05); }
    .kinds button { height: 24px; border-radius: 8px; }
    .foot { display: flex; justify-content: flex-end; gap: 4px; margin-top: 8px; }
    .foot small { font-weight: 400; color: #737373; }
    .box { position: fixed; pointer-events: none; border: 2px solid #2f8fff; border-radius: 4px; background: rgba(47,143,255,.1); }
    .pin { position: fixed; pointer-events: none; display: grid; place-items: center; min-width: 20px; height: 20px; border-radius: 10px; background: #2f8fff; color: #fff; font-size: 11px; }
    canvas { position: fixed; inset: 0; width: 100%; height: 100%; pointer-events: none; }
    canvas.live { pointer-events: auto; cursor: crosshair; }
    .quiet .panel { visibility: hidden; }
  `;
  // A page's content policy can refuse a <style> tag, but not this.
  try {
    const sheet = new CSSStyleSheet();
    sheet.replaceSync(CSS_TEXT);
    shadow.adoptedStyleSheets = [sheet];
  } catch {
    shadow.append(el("style", "", { textContent: CSS_TEXT }));
  }

  const layer = el("div");
  const canvas = el("canvas");
  layer.append(canvas);
  shadow.append(layer);
  root.append(host);

  let mode = MODE;
  let picks = [];
  let adding = false;
  let kind = "change";
  let note = null;
  let count = 0;
  let strokes = [];
  let stroke = null;
  const pins = [];
  const hover = el("div", "box");
  hover.style.display = "none";
  layer.append(hover);

  const short = (text, max) => (text.length > max ? text.slice(0, max - 1) + "…" : text);
  // A form field goes by its label.
  const fieldLabel = (node) => (node.labels?.[0] ?? (node.matches("input,select,textarea") && node.previousElementSibling?.tagName === "LABEL" ? node.previousElementSibling : null))?.innerText;
  const words = (node) => short((fieldLabel(node) || node.innerText || node.getAttribute("aria-label") || node.getAttribute("alt") || node.getAttribute("placeholder") || "").trim().replace(/\s+/g, " "), 60);
  const tagOf = (node) => node.tagName.toLowerCase() + (node.id ? "#" + node.id : "") + [...node.classList].slice(0, 2).map((name) => "." + name).join("");
  const nameOf = (node) => (words(node) ? tagOf(node) + ' "' + words(node) + '"' : tagOf(node));
  const cssPath = (node) => {
    const parts = [];
    while (node && node.nodeType === 1 && parts.length < 6) {
      let part = node.tagName.toLowerCase();
      if (node.id) {
        parts.unshift(part + "#" + CSS.escape(node.id));
        break;
      }
      const names = [...node.classList].filter((name) => !/[:[\]]/.test(name)).slice(0, 2);
      if (names.length) part += "." + names.map((name) => CSS.escape(name)).join(".");
      const parent = node.parentElement;
      const same = parent ? [...parent.children].filter((child) => child.tagName === node.tagName) : [];
      if (same.length > 1) part += ":nth-of-type(" + (same.indexOf(node) + 1) + ")";
      parts.unshift(part);
      node = parent;
    }
    return parts.join(" > ");
  };
  // How it looks now, so the agent doesn't have to guess.
  const STYLES = ["display", "color", "background-color", "font-family", "font-size", "font-weight", "line-height", "padding", "margin", "gap", "border", "border-radius", "box-shadow", "opacity"];
  const DULL = new Set(["", "none", "normal", "0px", "1", "auto", "rgba(0, 0, 0, 0)"]);
  const stylesOf = (node) => {
    const now = getComputedStyle(node);
    const box = node.getBoundingClientRect();
    const lines = ["size: " + Math.round(box.width) + "x" + Math.round(box.height)];
    for (const name of STYLES) {
      const value = now.getPropertyValue(name).trim();
      if (!DULL.has(value) && !/^0px none/.test(value)) lines.push(name + ": " + short(value, 120));
    }
    return lines.join("; ");
  };

  const strokeBox = () => {
    const points = strokes.flat();
    const xs = points.map((point) => point[0]);
    const ys = points.map((point) => point[1]);
    const left = Math.min(...xs);
    const top = Math.min(...ys);
    return { left, top, right: Math.max(...xs), bottom: Math.max(...ys) };
  };
  const area = () => {
    const boxes = picks.map((pick) => pick.node.getBoundingClientRect());
    if (strokes.length) boxes.push(strokeBox());
    return {
      left: Math.min(...boxes.map((box) => box.left)),
      top: Math.min(...boxes.map((box) => box.top)),
      right: Math.max(...boxes.map((box) => box.right)),
      bottom: Math.max(...boxes.map((box) => box.bottom)),
    };
  };
  const place = (node, box) => Object.assign(node.style, { display: "block", left: box.left + "px", top: box.top + "px", width: box.right - box.left + "px", height: box.bottom - box.top + "px" });

  const layout = () => {
    for (const pick of picks) place(pick.box, pick.node.getBoundingClientRect());
    for (const pin of pins) {
      const box = pin.node ? pin.node.getBoundingClientRect() : pin.at;
      pin.mark.style.left = Math.max(2, box.left - 10) + "px";
      pin.mark.style.top = Math.max(2, box.top - 10) + "px";
      pin.mark.style.display = pin.node && !pin.node.isConnected ? "none" : "grid";
    }
    if (!note || (!picks.length && !strokes.length)) return;
    const box = area();
    const height = note.offsetHeight;
    const width = note.offsetWidth;
    const below = box.bottom + 8;
    const top = below + height < innerHeight - 8 ? below : box.top - height - 8 > 8 ? box.top - height - 8 : Math.max(8, innerHeight - height - 60);
    note.style.top = top + "px";
    note.style.left = Math.min(Math.max(8, box.left), Math.max(8, innerWidth - width - 8)) + "px";
  };

  const paint = () => {
    const ratio = devicePixelRatio || 1;
    canvas.width = innerWidth * ratio;
    canvas.height = innerHeight * ratio;
    const pen = canvas.getContext("2d");
    pen.scale(ratio, ratio);
    Object.assign(pen, { strokeStyle: "#2f8fff", lineWidth: 3, lineCap: "round", lineJoin: "round" });
    for (const points of stroke ? [...strokes, stroke] : strokes) {
      pen.beginPath();
      points.forEach(([x, y], i) => (i ? pen.lineTo(x, y) : pen.moveTo(x, y)));
      pen.stroke();
    }
  };

  const clearNote = () => {
    for (const pick of picks) pick.box.remove();
    picks = [];
    strokes = [];
    adding = false;
    note?.remove();
    note = null;
    hover.style.display = "none";
    paint();
  };

  const send = (text) => {
    const nodes = picks.map((pick) => pick.node);
    // A drawing without a picked element is about what lies under its middle.
    if (!nodes.length && strokes.length) {
      const box = strokeBox();
      const under = doc.elementsFromPoint((box.left + box.right) / 2, (box.top + box.bottom) / 2).find((node) => node !== host);
      if (under) nodes.push(under);
    }
    if (!nodes.length) return;
    const box = area();
    const pad = 12;
    const left = Math.max(0, box.left - pad);
    const top = Math.max(0, box.top - pad);
    const payload = {
      key: KEY,
      url: location.href,
      selector: nodes.map(cssPath).join(", "),
      label: nodes.map(nameOf).join(" and "),
      html: nodes.map((node) => node.outerHTML.slice(0, 1200)).join("\n").slice(0, 2400),
      styles: nodes.slice(0, 3).map(stylesOf).join("\n"),
      note: text,
      kind: text ? kind : "",
      drawn: strokes.length > 0,
      rect: { x: left, y: top, width: Math.min(innerWidth, box.right + pad) - left, height: Math.min(innerHeight, box.bottom + pad) - top },
    };
    count += 1;
    const mark = el("div", "pin", { textContent: String(count) });
    pins.push({ mark, node: strokes.length ? null : nodes[0], at: box });
    // The picture shows the page and the drawing, not these controls.
    layer.classList.add("quiet");
    hover.style.display = "none";
    note?.remove();
    note = null;
    clearTimeout(timer);
    timer = setTimeout(done, 2500);
    location.href = "kontinue-annotate://pick?d=" + encodeURIComponent(JSON.stringify(payload));
  };
  let timer = 0;
  // Called once the app has its picture, or after a moment without one.
  const done = () => {
    clearTimeout(timer);
    if (!layer.classList.contains("quiet")) return;
    layer.classList.remove("quiet");
    clearNote();
    for (const pin of pins) if (!pin.mark.isConnected) layer.append(pin.mark);
    layout();
  };

  const iconButton = (name, title, run) => {
    const button = el("button", "icon", { title, onclick: run }, icon(name));
    button.setAttribute("aria-label", title);
    return button;
  };
  const swap = (from, to) => {
    if (!to || to === root || to === host) return;
    const pick = picks[picks.length - 1];
    if (pick?.node !== from) return;
    pick.node = to;
    title();
    layout();
  };
  let title = () => {};

  const openNote = () => {
    if (note) return title(), layout();
    const tag = el("p", "tag");
    title = () => {
      const last = picks[picks.length - 1];
      tag.replaceChildren(...(last ? [last.node.tagName.toLowerCase() + " ", el("b", "", { textContent: words(last.node) || last.node.id || "" })] : ["Drawing"]), picks.length > 1 ? " and " + (picks.length - 1) + " more" : "");
    };
    const text = el("textarea", "", { placeholder: "What should change?" });
    const kinds = el("div", "kinds");
    const choices = [["change", "Change", "What should change?"], ["question", "Question", "What do you want to know?"]].map(([value, label, hint]) => {
      const button = el("button", value === kind ? "on" : "", { textContent: label, onclick: () => {
        kind = value;
        for (const [other, node] of choices) node.className = other === kind ? "on" : "";
        text.placeholder = hint;
        text.focus();
      } });
      return [value, button];
    });
    if (kind === "question") text.placeholder = "What do you want to know?";
    kinds.append(...choices.map(([, button]) => button));
    const add = () => (text.value.trim() ? send(text.value.trim()) : text.focus());
    const last = () => picks[picks.length - 1]?.node;
    const head = el("div", "head", {}, tag);
    if (picks.length) {
      const trail = [];
      head.append(
        iconButton("up", "Select what it sits in", () => {
          const node = last();
          if (node?.parentElement && node.parentElement !== root) trail.push(node);
          swap(node, node?.parentElement);
        }),
        iconButton("down", "Select what is inside it", () => swap(last(), trail.pop() ?? last()?.firstElementChild)),
        iconButton("plus", "Add another element", () => {
          adding = true;
        }),
        iconButton("copy", "Copy its selector", () => void navigator.clipboard?.writeText(cssPath(last())).catch(() => {})),
      );
    } else {
      head.append(iconButton("undo", "Undo the last line", () => {
        strokes.pop();
        paint();
        if (strokes.length) layout();
        else clearNote();
      }));
    }
    note = el("div", "panel note", {}, head, text, kinds, el("div", "foot", {}, el("button", "", { textContent: "Cancel", onclick: clearNote }), el("button", "primary", { onclick: add }, "Add ", el("small", "", { textContent: "⌘↵" }))));
    note.addEventListener("keydown", (event) => {
      event.stopPropagation();
      if (event.key === "Escape") clearNote();
      if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) {
        event.preventDefault();
        add();
      }
    });
    layer.append(note);
    title();
    layout();
    text.focus();
  };

  const setMode = (next) => {
    clearNote();
    mode = next;
    for (const [value, button] of modes) button.classList.toggle("on", value === mode);
    canvas.className = mode === "draw" ? "live" : "";
  };
  const stop = () => {
    clearTimeout(timer);
    for (const [name, run] of listeners) window.removeEventListener(name, run, true);
    removeEventListener("scroll", layout, true);
    removeEventListener("resize", resized);
    host.remove();
    window.__kontinueTools = null;
  };
  const close = () => {
    stop();
    location.href = "kontinue-annotate://pick?d=" + encodeURIComponent(JSON.stringify({ key: KEY, closed: true }));
  };

  const modes = [["grab", "Grab", "Send an element as it is"], ["annotate", "Annotate", "Write a note on an element"], ["draw", "Draw", "Draw on the page and write a note"]].map(([value, label, hint]) => [value, el("button", "", { title: hint, onclick: () => setMode(value) }, icon(value), label)]);
  const bar = el("div", "panel bar", {}, ...modes.map(([, button]) => button), el("div", "rule"), iconButton("close", "Done", close));
  layer.append(bar);

  // The page keeps its own clicks to itself while something is being picked.
  const ours = (event) => event.composedPath()[0] === host || event.target === host;
  const picking = () => mode !== "draw" && (!note || adding) && !layer.classList.contains("quiet");
  const target = (event) => (event.target instanceof Element ? event.target : null);
  const listeners = [
    ["mousemove", (event) => {
      const node = target(event);
      if (ours(event) || !picking() || !node) return void (hover.style.display = "none");
      place(hover, node.getBoundingClientRect());
    }],
    ["click", (event) => {
      if (ours(event)) return;
      const node = target(event);
      if (mode === "draw" || !node) return;
      event.preventDefault();
      event.stopPropagation();
      if (!picking()) return;
      const box = el("div", "box");
      layer.prepend(box);
      picks.push({ node, box });
      adding = false;
      hover.style.display = "none";
      layout();
      if (mode === "grab") send("");
      else openNote();
    }],
    ...["mousedown", "mouseup", "pointerdown", "pointerup"].map((name) => [name, (event) => {
      if (ours(event) || mode === "draw") return;
      event.preventDefault();
      event.stopPropagation();
    }]),
    ["keydown", (event) => {
      if (event.key !== "Escape" || ours(event)) return;
      event.preventDefault();
      event.stopPropagation();
      if (note) clearNote();
      else close();
    }],
  ];
  for (const [name, run] of listeners) window.addEventListener(name, run, true);
  const resized = () => {
    paint();
    layout();
  };
  addEventListener("scroll", layout, true);
  addEventListener("resize", resized);

  canvas.addEventListener("pointerdown", (event) => {
    canvas.setPointerCapture(event.pointerId);
    stroke = [[event.clientX, event.clientY]];
  });
  canvas.addEventListener("pointermove", (event) => {
    if (!stroke) return;
    stroke.push([event.clientX, event.clientY]);
    paint();
  });
  canvas.addEventListener("pointerup", () => {
    if (stroke && stroke.length > 2) {
      strokes.push(stroke);
      openNote();
    }
    stroke = null;
    paint();
  });

  setMode(mode);
  window.__kontinueTools = { stop, done };
})(__KEY__, __MODE__);

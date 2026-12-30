// Runs in every page of the browser before the page's own scripts: keeps what
// went wrong, so an agent can ask, and gives elements numbers it can name.
(() => {
  if (window.top !== window || window.__kontinue) return;
  addEventListener("pointerdown", () => window.ipc?.postMessage('{"kontinue":"here"}'), true);
  const log = [];
  const say = (kind, parts) => {
    const text = parts.map((part) => {
      if (part instanceof Error) return part.stack || String(part);
      if (typeof part === "string") return part;
      try { return JSON.stringify(part) ?? String(part); } catch { return String(part); }
    }).join(" ").slice(0, 2000);
    log.push({ kind, text });
    if (log.length > 200) log.shift();
  };
  for (const kind of ["error", "warn", "log", "info"]) {
    const own = console[kind];
    console[kind] = function (...parts) { say(kind, parts); return own.apply(this, parts); };
  }
  addEventListener("error", (event) => say("error", [event.error || event.message || `${event.target?.tagName ?? "Something"} didn't load: ${event.target?.src ?? event.target?.href ?? ""}`]), true);
  addEventListener("unhandledrejection", (event) => say("error", [event.reason]));

  let known = new Map();
  const visible = (node) => {
    const box = node.getBoundingClientRect();
    if (box.width < 1 || box.height < 1) return false;
    const style = getComputedStyle(node);
    return style.visibility !== "hidden" && style.display !== "none" && Number(style.opacity) > 0.01;
  };
  const words = (text) => (text || "").replace(/\s+/g, " ").trim().slice(0, 160);
  const name = (node) => words(node.getAttribute("aria-label") || node.labels?.[0]?.innerText || node.getAttribute("placeholder") || node.innerText || node.value || node.getAttribute("title") || node.getAttribute("alt") || node.getAttribute("name"));
  const ACTS = "a[href],button,input,textarea,select,summary,[role=button],[role=link],[role=tab],[role=menuitem],[role=checkbox],[role=switch],[role=option],[contenteditable=true],[onclick]";

  /** The page as a list an agent can read: headings, text, and numbered things to use. */
  const read = (all) => {
    known = new Map();
    const lines = [];
    let last = "";
    const add = (line) => { if (line && line !== last) lines.push((last = line)); };
    const walk = (node) => {
      if (lines.length > 600) return;
      if (node.nodeType === 3) { const said = words(node.textContent); if (said) add(said); return; }
      if (node.nodeType !== 1 || /^(SCRIPT|STYLE|NOSCRIPT|TEMPLATE|SVG|HEAD)$/i.test(node.tagName) || !visible(node) && getComputedStyle(node).display !== "contents") return;
      const box = node.getBoundingClientRect();
      if (!all && box.width > 0 && (box.bottom < 0 || box.top > innerHeight)) return;
      if (node.matches(ACTS)) {
        const id = `e${known.size + 1}`;
        known.set(id, node);
        const kind = node.getAttribute("role") || (node.tagName === "A" ? "link" : node.tagName === "INPUT" ? node.type : node.tagName.toLowerCase());
        const now = [/^(checkbox|radio)$/.test(node.type) && node.checked ? "checked" : "", node.disabled ? "disabled" : "", /^(INPUT|TEXTAREA|SELECT)$/.test(node.tagName) && node.type !== "password" && node.value ? `value "${words(node.value)}"` : ""].filter(Boolean).join(", ");
        add(`[${id}] ${kind} "${name(node)}"${now ? ` (${now})` : ""}`);
        return;
      }
      if (/^H[1-6]$/.test(node.tagName)) return add(`${"#".repeat(Number(node.tagName[1]))} ${words(node.innerText)}`);
      if (node.tagName === "IMG") return add(`image "${words(node.alt) || "no description"}"`);
      for (const child of (node.shadowRoot || node).childNodes) walk(child);
    };
    if (document.body) walk(document.body);
    return { url: location.href, title: document.title, page: lines.join("\n"), below: !all && document.documentElement.scrollHeight - innerHeight - scrollY > 40 };
  };
  const find = (what) => {
    if (known.has(what)) return known.get(what).isConnected ? known.get(what) : null;
    try { const found = document.querySelector(what); if (found) return found; } catch {}
    const said = what.toLowerCase();
    return [...document.querySelectorAll(ACTS)].filter(visible).find((node) => name(node).toLowerCase() === said) || [...document.querySelectorAll(ACTS)].filter(visible).find((node) => name(node).toLowerCase().includes(said)) || null;
  };
  const act = (what, on, text) => {
    const node = find(on);
    if (!node) return { error: `Nothing here is called "${on}". Read the page again.` };
    node.scrollIntoView({ block: "center", inline: "center", behavior: "instant" });
    const label = name(node) || node.tagName.toLowerCase();
    if (what === "click") {
      const box = node.getBoundingClientRect();
      const at = { bubbles: true, cancelable: true, composed: true, clientX: box.left + box.width / 2, clientY: box.top + box.height / 2, button: 0 };
      for (const kind of ["pointerdown", "mousedown"]) node.dispatchEvent(new (kind[0] === "p" ? PointerEvent : MouseEvent)(kind, { ...at, buttons: 1 }));
      node.focus?.();
      for (const kind of ["pointerup", "mouseup"]) node.dispatchEvent(new (kind[0] === "p" ? PointerEvent : MouseEvent)(kind, at));
      node.click();
      return { done: `Clicked "${label}".` };
    }
    if (node.tagName === "SELECT") {
      const pick = [...node.options].find((one) => one.value === text || words(one.text).toLowerCase() === text.toLowerCase());
      if (!pick) return { error: `"${label}" has no choice "${text}". It has: ${[...node.options].map((one) => words(one.text)).join(", ")}` };
      node.value = pick.value;
    } else if (node.isContentEditable) {
      node.focus();
      document.execCommand("selectAll");
      document.execCommand("insertText", false, text);
      return { done: `Typed into "${label}".` };
    } else if ("value" in node) {
      node.focus();
      // React keeps its own copy of the value and only looks when the setter below it is used.
      const own = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(node), "value");
      own?.set ? own.set.call(node, text) : (node.value = text);
    } else return { error: `"${label}" can't be typed into.` };
    node.dispatchEvent(new Event("input", { bubbles: true }));
    node.dispatchEvent(new Event("change", { bubbles: true }));
    return { done: `Set "${label}".` };
  };
  const press = (key) => {
    const node = document.activeElement || document.body;
    const more = { key, code: key, bubbles: true, cancelable: true };
    const go = node.dispatchEvent(new KeyboardEvent("keydown", more));
    node.dispatchEvent(new KeyboardEvent("keyup", more));
    if (key === "Enter" && go && node.form) node.form.requestSubmit?.();
    return { done: `Pressed ${key}.` };
  };
  /** The page as it looks now, as plain HTML and only the CSS it uses: for Design. */
  const take = () => {
    const whole = (value, from) => { try { return new URL(value, from).href; } catch { return value; } };
    const urls = (css, from) => css.replace(/url\((['"]?)(?!data:|#)([^'")]+)\1\)/g, (_, _q, path) => `url("${whole(path, from)}")`);
    const uses = (selector) => {
      if (/^(:root|:host|html|body|\*|\.dark|\[data-(theme|mode))/.test(selector)) return true;
      const bare = selector.replace(/::[\w-]+(\([^)]*\))?/g, "").replace(/:(hover|focus|focus-visible|focus-within|active|disabled|enabled|checked|visited|target|open|placeholder-shown|autofill|user-invalid|invalid|valid)\b/g, "").replace(/([\s>+~(,]|^)(?=[\s>+~),]|$)/g, "$1*");
      try { return !!document.querySelector(bare.trim() || "*"); } catch { return false; }
    };
    const frames = new Set();
    const walk = (rules, from, up) => {
      let text = "";
      for (const rule of rules) {
        if (rule.selectorText != null && rule.style) {
          const parts = rule.selectorText.split(/,(?![^(]*\))/).map((one) => one.trim());
          const mine = (up ? up.flatMap((outer) => parts.map((one) => (one.includes("&") ? one.replaceAll("&", outer) : `${outer} ${one}`))) : parts).filter(uses);
          if (!mine.length) continue;
          const set = rule.style.cssText;
          if (set) { text += `${mine.join(", ")} { ${urls(set, from)} }\n`; for (const [, name] of set.matchAll(/animation(?:-name)?:\s*([^;]+)/g)) name.split(/[\s,]+/).forEach((one) => frames.add(one)); }
          if (rule.cssRules?.length) text += walk(rule.cssRules, from, mine);
        } else if (rule instanceof CSSMediaRule) { const inner = walk(rule.cssRules, from, up); if (inner && !/print/.test(rule.conditionText)) text += `@media ${rule.conditionText} {\n${inner}}\n`; }
        else if (rule instanceof CSSSupportsRule) { if (CSS.supports(rule.conditionText)) text += walk(rule.cssRules, from, up); }
        else if (rule instanceof CSSImportRule) { try { text += walk(rule.styleSheet.cssRules, rule.styleSheet.href || from, up); } catch {} }
        else if (rule instanceof CSSFontFaceRule) text += `${urls(rule.cssText, from)}\n`;
        else if (rule.style && up) text += `${up.join(", ")} { ${urls(rule.style.cssText, from)} }\n`;
        else if (rule.cssRules && !(rule instanceof CSSKeyframesRule)) text += walk(rule.cssRules, from, up);
      }
      return text;
    };
    let css = "", moves = "";
    for (const sheet of [...document.styleSheets, ...(document.adoptedStyleSheets || [])]) { try { if (!sheet.disabled) css += walk(sheet.cssRules, sheet.href || location.href); } catch {} }
    for (const sheet of document.styleSheets) { try { for (const rule of sheet.cssRules) if (rule instanceof CSSKeyframesRule && frames.has(rule.name)) moves += `${rule.cssText}\n`; } catch {} }
    const body = document.body.cloneNode(true);
    const live = [...document.body.querySelectorAll("input,textarea,select")];
    [...body.querySelectorAll("input,textarea,select")].forEach((node, at) => { const now = live[at]; if (now?.type === "password") return; if (now?.tagName === "TEXTAREA") node.textContent = now.value; else if (now?.tagName === "INPUT" && now.value) node.setAttribute("value", now.value); });
    for (const node of body.querySelectorAll("script,style,noscript,link,template,iframe,object,embed,next-route-announcer,nextjs-portal")) node.remove();
    for (const node of body.querySelectorAll("[src],[href],[srcset],[poster]")) {
      for (const name of ["src", "href", "poster"]) { const value = node.getAttribute(name); if (value && !/^(#|data:|mailto:|tel:)/.test(value)) node.setAttribute(name, whole(value, location.href)); }
      const set = node.getAttribute("srcset");
      if (set) node.setAttribute("srcset", set.split(/,\s+/).map((one) => { const [path, size] = one.trim().split(/\s+/); return [whole(path, location.href), size].filter(Boolean).join(" "); }).join(", "));
    }
    const root = document.documentElement;
    return { title: document.title, url: location.href, html: body.innerHTML, css: moves + css, htmlClass: root.className, bodyClass: document.body.className, width: innerWidth, height: innerHeight };
  };
  Object.defineProperty(window, "__kontinue", { value: Object.freeze({ log, read, act, press, take, scroll: (by) => { scrollBy({ top: by, behavior: "instant" }); return { done: `At ${Math.round(scrollY)} of ${document.documentElement.scrollHeight - innerHeight}.` }; } }) });
})();

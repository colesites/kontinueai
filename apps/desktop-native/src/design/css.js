// CSS as the text it is written in: read into rules, changed, written back the
// same way. The browser's own copy would drop what it doesn't know and spell
// every shorthand out, and this text ends up in your project.
const Css = (() => {
  const strip = (text) => text.replace(/\/\*[\s\S]*?\*\//g, "");

  /** Splits at a mark that is not inside brackets or quotes. */
  const split = (text, mark) => {
    const out = [];
    let depth = 0, quote = "", from = 0;
    for (let at = 0; at < text.length; at += 1) {
      const c = text[at];
      if (quote) { if (c === quote && text[at - 1] !== "\\") quote = ""; continue; }
      if (c === '"' || c === "'") quote = c;
      else if (c === "(" || c === "[" || c === "{") depth += 1;
      else if (c === ")" || c === "]" || c === "}") depth -= 1;
      else if (c === mark && depth === 0) { out.push(text.slice(from, at)); from = at + 1; }
    }
    out.push(text.slice(from));
    return out;
  };

  const declarations = (text) => split(text, ";").map((one) => {
    const at = one.indexOf(":");
    return at < 0 ? null : [one.slice(0, at).trim(), one.slice(at + 1).trim()];
  }).filter((one) => one && one[0] && one[1]).map(([name, value]) => [name.startsWith("--") ? name : name.toLowerCase(), value]);

  const parse = (source) => {
    const text = strip(source);
    const read = (from, inside) => {
      const nodes = [];
      let at = from;
      for (;;) {
        while (at < text.length && /[\s;]/.test(text[at])) at += 1;
        if (at >= text.length) return [nodes, at];
        if (text[at] === "}") { if (inside) return [nodes, at + 1]; at += 1; continue; }
        let end = at, quote = "", round = 0;
        for (; end < text.length; end += 1) {
          const c = text[end];
          if (quote) { if (c === quote) quote = ""; continue; }
          if (c === '"' || c === "'") quote = c;
          else if (c === "(") round += 1;
          else if (c === ")") round -= 1;
          else if (round === 0 && (c === "{" || c === ";" || c === "}")) break;
        }
        const head = text.slice(at, end).trim();
        if (text[end] !== "{") { if (head.startsWith("@")) nodes.push({ raw: `${head};` }); at = end + (text[end] === ";" ? 1 : 0); if (end >= text.length) return [nodes, end]; continue; }
        if (/^@(media|supports|container|layer)/i.test(head)) {
          const [inner, next] = read(end + 1, true);
          nodes.push({ at: head.replace(/\s+/g, " "), nodes: inner });
          at = next;
          continue;
        }
        let depth = 1, close = end + 1;
        for (quote = ""; close < text.length && depth > 0; close += 1) {
          const c = text[close];
          if (quote) { if (c === quote) quote = ""; } else if (c === '"' || c === "'") quote = c; else if (c === "{") depth += 1; else if (c === "}") depth -= 1;
        }
        const body = text.slice(end + 1, depth === 0 ? close - 1 : close);
        // Keyframes, fonts and nested rules stay exactly as written.
        if (head.startsWith("@") || body.includes("{")) nodes.push({ raw: `${head} {${body}}` });
        else nodes.push({ rule: head.replace(/\s+/g, " "), set: declarations(body) });
        at = close;
      }
    };
    return read(0, false)[0];
  };

  const write = (nodes, pad = "") => nodes.map((node) => {
    if (node.raw) return pad + node.raw.trim();
    if (node.at) return node.nodes.length ? `${pad}${node.at} {\n${write(node.nodes, `${pad}  `)}\n${pad}}` : "";
    return node.set.length ? `${pad}${node.rule} { ${node.set.map(([name, value]) => `${name}: ${value}`).join("; ")} }` : "";
  }).filter(Boolean).join("\n");

  /** Every rule with where it stands: `at` is the media query around it, or "". */
  const rules = (nodes, at = "") => nodes.flatMap((node) => (node.rule ? [{ node, at }] : node.nodes ? rules(node.nodes, at ? `${at} ${node.at}` : node.at) : []));

  const STATES = /:(hover|focus-visible|focus-within|focus|active|disabled|checked)$/;
  /** `.a:hover` is `.a` in the state `:hover`. */
  const state = (selector) => { const found = STATES.exec(selector.trim()); return found ? [selector.trim().slice(0, found.index), found[0]] : [selector.trim(), ""]; };

  const weight = (selector) => {
    const bare = selector.replace(/:where\([^)]*\)/g, "").replace(/:(not|is|has)\(/g, "(").replace(/::[\w-]+/g, " x ");
    const ids = (bare.match(/#[\w-]+/g) || []).length;
    const classes = (bare.match(/\.[\w-]+|\[[^\]]*\]|:(?!:)[\w-]+/g) || []).length;
    const tags = (bare.replace(/#[\w-]+|\.[\w-]+|\[[^\]]*\]|:[\w-]+/g, " ").match(/[a-z][\w-]*/gi) || []).length;
    return ids * 10000 + classes * 100 + tags;
  };

  /** Which longhands a property speaks for, where it matters to who wins. */
  const covers = (name, wanted) => name === wanted || (wanted.startsWith(`${name}-`) && !name.startsWith("--")) || (name === "background" && wanted === "background-color") || (name === "font" && /^(line-height|font-)/.test(wanted)) || (name === "flex" && wanted.startsWith("flex-") && !/direction|wrap/.test(wanted)) || (name === "gap" && /gap$/.test(wanted)) || (name === "inset" && /^(top|right|bottom|left)$/.test(wanted));

  const get = (rule, name) => { for (let at = rule.set.length - 1; at >= 0; at -= 1) if (rule.set[at][0] === name) return rule.set[at][1]; return null; };
  const put = (rule, name, value) => {
    // What it replaces goes, and the shorter names it speaks for: they would win or be dead.
    rule.set = rule.set.filter(([had]) => had !== name && !(value !== null && covers(name, had) && had !== name));
    if (value !== null) rule.set.push([name, value]);
  };
  return { parse, write, rules, state, weight, covers, get, put, split };
})();
if (typeof module !== "undefined") module.exports = Css;

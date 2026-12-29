// Every box a person sees on a page, as numbers. Run on a design and on what was
// built from it, the two lists can be compared.
const measure = (doc, most = 900) => {
  const view = doc.defaultView;
  // One spelling for every way to write a colour; "" for none at all.
  const brush = Object.assign(doc.createElement("canvas"), { width: 1, height: 1 }).getContext("2d", { willReadFrequently: true });
  const known = new Map([["transparent", ""], ["rgba(0, 0, 0, 0)", ""]]);
  const color = (value) => {
    if (known.has(value)) return known.get(value);
    brush.clearRect(0, 0, 1, 1);
    brush.fillStyle = value;
    brush.fillRect(0, 0, 1, 1);
    const [r, g, b, a] = brush.getImageData(0, 0, 1, 1).data;
    const hex = a ? `#${[r, g, b, ...(a < 255 ? [a] : [])].map((n) => n.toString(16).padStart(2, "0")).join("")}` : "";
    known.set(value, hex);
    return hex;
  };
  const round = (n) => Math.round(n * 10) / 10;
  const out = [];
  const walk = (node, depth) => {
    if (out.length >= most || /^(SCRIPT|STYLE|TEMPLATE|NOSCRIPT)$/i.test(node.tagName)) return;
    const style = view.getComputedStyle(node);
    if (style.display === "none" || style.visibility === "hidden" || Number(style.opacity) < 0.02) return;
    const box = node.getBoundingClientRect();
    const svg = node.tagName.toLowerCase() === "svg";
    const own = [...node.childNodes].filter((one) => one.nodeType === 3).map((one) => one.textContent).join(" ").replace(/\s+/g, " ").trim();
    const field = /^(INPUT|TEXTAREA|SELECT)$/.test(node.tagName);
    const said = own || (field ? node.value || node.placeholder || "" : "");
    const line = Number.parseFloat(style.borderTopWidth) || Number.parseFloat(style.borderBottomWidth) || Number.parseFloat(style.borderLeftWidth) || 0;
    const painted = color(style.backgroundColor) || style.backgroundImage !== "none" || line > 0 || style.boxShadow !== "none";
    if (box.width >= 1 && box.height >= 1 && (said || painted || svg || field || /^(IMG|VIDEO|CANVAS)$/.test(node.tagName))) {
      let at = box;
      if (own && !painted) {
        // Where the words are, not how wide the line they stand in is.
        const range = doc.createRange();
        range.selectNodeContents(node);
        const words = range.getBoundingClientRect();
        if (words.width > 0) at = words;
      }
      const one = { tag: svg ? "svg" : node.tagName.toLowerCase(), x: round(at.left + view.scrollX), y: round(at.top + view.scrollY), w: round(at.width), h: round(at.height), depth };
      if (said) Object.assign(one, { text: said.slice(0, 200), font: style.fontFamily.split(",")[0].replace(/["']/g, ""), size: round(Number.parseFloat(style.fontSize)), weight: Number(style.fontWeight), line: style.lineHeight === "normal" ? 0 : round(Number.parseFloat(style.lineHeight)), color: color(style.color), spacing: style.letterSpacing === "normal" ? 0 : round(Number.parseFloat(style.letterSpacing)) });
      if (svg) one.color = color(style.color);
      if (color(style.backgroundColor)) one.fill = color(style.backgroundColor);
      if (line > 0) one.border = `${line}px ${color(Number.parseFloat(style.borderTopWidth) ? style.borderTopColor : Number.parseFloat(style.borderBottomWidth) ? style.borderBottomColor : style.borderLeftColor)}`;
      if (Number.parseFloat(style.borderTopLeftRadius)) one.radius = round(Number.parseFloat(style.borderTopLeftRadius));
      if (style.boxShadow !== "none") one.shadow = style.boxShadow;
      out.push(one);
    }
    if (!svg) for (const child of (node.shadowRoot || node).children) walk(child, depth + 1);
  };
  if (doc.body) walk(doc.body, 0);
  return out;
};
if (typeof module !== "undefined") module.exports = measure;

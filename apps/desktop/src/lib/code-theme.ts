// One set of syntax colours for every place the app shows code: chat, diffs
// and the editor. Warm words (keywords, tags), cool names (functions, types),
// green text, amber values. No purple.

import type { ThemeRegistrationRaw } from "shiki/types";

type Palette = {
  background: string;
  text: string;
  comment: string;
  keyword: string;
  string: string;
  value: string;
  name: string;
  type: string;
  property: string;
  punctuation: string;
  added: string;
  removed: string;
};

const DARK: Palette = {
  background: "#000000",
  text: "#e6e6ea",
  comment: "#7f7f88",
  keyword: "#f59a84",
  string: "#a3cf93",
  value: "#ecbc6e",
  name: "#82bdff",
  type: "#73cfc4",
  property: "#c6d2de",
  punctuation: "#a2a2aa",
  added: "#4fc587",
  removed: "#ff7068",
};

const LIGHT: Palette = {
  background: "#ffffff",
  text: "#1f1f23",
  comment: "#73737b",
  keyword: "#b23a22",
  string: "#256e3c",
  value: "#8c5a05",
  name: "#0d5bb0",
  type: "#0b6b62",
  property: "#34495c",
  punctuation: "#5d5d65",
  added: "#1a7f4e",
  removed: "#c92a22",
};

function theme(name: string, type: "light" | "dark", c: Palette): ThemeRegistrationRaw {
  const rule = (scope: string[], foreground: string, fontStyle?: string) => ({
    scope,
    settings: { foreground, ...(fontStyle ? { fontStyle } : {}) },
  });
  const tokenColors = [
    { settings: { foreground: c.text, background: c.background } },
    rule(["comment", "punctuation.definition.comment", "string.comment"], c.comment),
    rule(["keyword", "storage", "storage.type", "storage.modifier", "keyword.control", "keyword.operator.new", "keyword.operator.expression", "variable.language", "entity.name.tag", "punctuation.definition.keyword", "markup.heading"], c.keyword),
    rule(["string", "string.quoted", "string.template", "punctuation.definition.string", "string.unquoted", "markup.inline.raw", "entity.other.inherited-class.css"], c.string),
    rule(["constant", "constant.numeric", "constant.language", "constant.other", "support.constant", "entity.other.attribute-name", "keyword.other.unit", "variable.other.constant", "constant.other.color"], c.value),
    rule(["entity.name.function", "support.function", "meta.function-call entity.name.function", "variable.function", "entity.name.method", "markup.underline.link"], c.name),
    rule(["entity.name.type", "entity.name.class", "entity.name.namespace", "support.type", "support.class", "entity.other.inherited-class", "support.class.component", "string.regexp", "constant.character.escape", "entity.name.type.module", "storage.type.primitive"], c.type),
    rule(["variable.other.property", "variable.other.object.property", "meta.object-literal.key", "support.type.property-name", "support.type.property-name.json", "support.variable.property", "variable.object.property"], c.property),
    rule(["variable", "variable.other", "variable.parameter", "meta.definition.variable", "meta.embedded", "source.embedded", "punctuation.section.embedded", "meta.jsx.children"], c.text),
    rule(["punctuation", "meta.brace", "keyword.operator", "punctuation.separator", "punctuation.terminator", "punctuation.definition.tag"], c.punctuation),
    rule(["entity.other.attribute-name.class.css", "entity.other.attribute-name.id.css", "entity.other.attribute-name.pseudo-class.css"], c.name),
    rule(["markup.bold"], c.text, "bold"),
    rule(["markup.italic"], c.text, "italic"),
    rule(["markup.inserted", "punctuation.definition.inserted", "meta.diff.header.to-file"], c.added),
    rule(["markup.deleted", "punctuation.definition.deleted", "meta.diff.header.from-file"], c.removed),
    rule(["markup.changed", "meta.diff.range"], c.value),
    rule(["invalid", "invalid.illegal"], c.removed),
  ];
  return {
    name,
    type,
    fg: c.text,
    bg: c.background,
    colors: { "editor.background": c.background, "editor.foreground": c.text },
    settings: tokenColors,
    tokenColors,
  } as ThemeRegistrationRaw;
}

export const codeThemeDark = theme("kontinue-dark", "dark", DARK);
export const codeThemeLight = theme("kontinue-light", "light", LIGHT);

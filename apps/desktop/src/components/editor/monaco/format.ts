// "Format document" for every language: the project's own Prettier or Biome,
// the language's standard tool (rustfmt, gofmt, ruff, …), or the Prettier
// that ships with the app when the project has none.

import { invoke } from "@tauri-apps/api/core";
import type { Options, Plugin } from "prettier";
import { readFile } from "@/components/panel/panel-api";
import { errorText } from "@/components/panel/panel-api";
import { monaco } from "./monaco";
import { LANGUAGES } from "./languages";

type Located = { root: string; path: string };
let locate: (uri: monaco.Uri) => Located | null = () => null;

/** Which project file a model is (set by ./documents.ts). */
export function setFormatLocator(find: (uri: monaco.Uri) => Located | null) {
  locate = find;
}

const load = (module: Promise<unknown>) => module.then((m) => ((m as { default?: Plugin }).default ?? m) as Plugin);
const estree = () => load(import("prettier/plugins/estree"));
const babel = () => load(import("prettier/plugins/babel"));
const typescript = () => load(import("prettier/plugins/typescript"));
const postcss = () => load(import("prettier/plugins/postcss"));
const html = () => load(import("prettier/plugins/html"));
const markdown = () => load(import("prettier/plugins/markdown"));
const yaml = () => load(import("prettier/plugins/yaml"));
const graphql = () => load(import("prettier/plugins/graphql"));

const PARSERS: Record<string, { parser: string; plugins: Array<() => Promise<Plugin>> }> = {
  ts: { parser: "typescript", plugins: [typescript, estree] },
  js: { parser: "babel", plugins: [babel, estree] },
  json: { parser: "json", plugins: [babel, estree] },
  jsonc: { parser: "jsonc", plugins: [babel, estree] },
  css: { parser: "css", plugins: [postcss] },
  scss: { parser: "scss", plugins: [postcss] },
  less: { parser: "less", plugins: [postcss] },
  html: { parser: "html", plugins: [html, babel, postcss, estree] },
  vue: { parser: "vue", plugins: [html, babel, typescript, postcss, estree] },
  md: { parser: "markdown", plugins: [markdown] },
  mdx: { parser: "mdx", plugins: [markdown, babel, estree] },
  yaml: { parser: "yaml", plugins: [yaml] },
  graphql: { parser: "graphql", plugins: [graphql] },
};
const BY_EXTENSION: Record<string, string> = {
  tsx: "ts", mts: "ts", cts: "ts", jsx: "js", mjs: "js", cjs: "js", htm: "html", yml: "yaml", gql: "graphql", markdown: "md", json5: "json", webmanifest: "json",
};

/**
 * Without a config, keep the file's own habits (quotes, semicolons) so
 * formatting tidies it instead of restyling every line.
 */
export function habits(text: string): Options {
  const single = (text.match(/'[^'"\n]*'/g) ?? []).length;
  const double = (text.match(/"[^'"\n]*"/g) ?? []).length;
  const statements = text.split("\n").filter((line) => /^\s*(import|export|const|let|var|return)\b/.test(line) && !/[{(\[,>=]\s*$/.test(line));
  const ended = statements.filter((line) => line.trimEnd().endsWith(";")).length;
  return { singleQuote: single > double, semi: !statements.length || ended * 2 >= statements.length };
}

async function projectConfig(root: string, path: string): Promise<Options | null> {
  const dirs = path.split("/").slice(0, -1).map((_, i, all) => all.slice(0, all.length - i).join("/"));
  for (const dir of [...dirs, ""]) {
    const at = (name: string) => (dir ? `${dir}/${name}` : name);
    for (const name of [".prettierrc", ".prettierrc.json"]) {
      const text = await readFile(root, at(name)).catch(() => null);
      if (text === null) continue;
      try {
        return withOverrides(JSON.parse(text), path);
      } catch {
        // YAML config: simple `key: value` lines cover nearly all of them.
        const entries = [...text.matchAll(/^(\w+):\s*(.+?)\s*$/gm)].map(([, key, value]) => [key, /^(true|false|\d+)$/.test(value) ? JSON.parse(value) : value.replace(/^["']|["']$/g, "")]);
        return entries.length ? Object.fromEntries(entries) : null;
      }
    }
    const manifest = await readFile(root, at("package.json")).catch(() => null);
    if (manifest) {
      try {
        const { prettier } = JSON.parse(manifest) as { prettier?: unknown };
        if (prettier && typeof prettier === "object") return withOverrides(prettier as Options, path);
      } catch {
        // Invalid package.json; ignore.
      }
    }
  }
  return null;
}

function withOverrides(config: Options & { overrides?: unknown }, _path: string): Options {
  const { overrides: _overrides, plugins: _plugins, ...options } = config;
  return options;
}

async function builtIn(model: monaco.editor.ITextModel, file: Located | null, text: string): Promise<string | null> {
  const name = model.uri.path.slice(model.uri.path.lastIndexOf("/") + 1);
  const extension = name.slice(name.lastIndexOf(".") + 1).toLowerCase();
  const setup = PARSERS[BY_EXTENSION[extension] ?? extension];
  if (!setup) return null;
  const [{ format }, config, ...plugins] = await Promise.all([
    import("prettier/standalone"),
    file ? projectConfig(file.root, file.path) : null,
    ...setup.plugins.map((plugin) => plugin()),
  ]);
  const { tabSize, insertSpaces } = model.getOptions();
  const defaults: Options = { tabWidth: tabSize, useTabs: !insertSpaces, ...habits(text) };
  return format(text, { ...(config ?? defaults), parser: setup.parser, plugins });
}

async function format(model: monaco.editor.ITextModel): Promise<string | null> {
  const text = model.getValue();
  const file = locate(model.uri);
  if (file) {
    const result = await invoke<{ text: string; tool: string } | null>("editor_format", { root: file.root, path: file.path, content: text });
    // An empty answer for real text means the tool skipped the file (ignored).
    if (result) return result.text || !text.trim() ? result.text : null;
  }
  return builtIn(model, file, text);
}

let onProblem: (model: monaco.editor.ITextModel, message: string) => void = () => {};

/** Where a failed format (a syntax error, usually) is shown. */
export function setFormatProblemHandler(handler: typeof onProblem) {
  onProblem = handler;
}

export function registerFormatting() {
  const selector = [...new Set(["typescript", "javascript", "json", "css", "scss", "less", "html", "xml", ...LANGUAGES.map((language) => language.id)])];
  monaco.languages.registerDocumentFormattingEditProvider(selector, {
    displayName: "Kontinue",
    async provideDocumentFormattingEdits(model) {
      const version = model.getVersionId();
      try {
        const formatted = await format(model);
        if (formatted === null) {
          onProblem(model, "There's no formatter for this kind of file. Install the language's own tool to use it here.");
          return [];
        }
        // You kept typing meanwhile; applying this would undo it.
        if (model.isDisposed() || model.getVersionId() !== version || formatted === model.getValue()) return [];
        return [{ range: model.getFullModelRange(), text: formatted }];
      } catch (error) {
        const message = errorText(error).split("\n")[0].replace(/\s*\(\d+:\d+\)$/, "");
        onProblem(model, `Couldn't format: ${message}`);
        return [];
      }
    },
  });
}

// Emmet, built in: `ul>li*3`, `.card`, `!` and CSS abbreviations like `m10`
// expand from the suggestion list (Tab or Enter).

import { monaco } from "./monaco";
import { SCRIPT_LANGUAGES, isScriptLanguage } from "./paths";
import { typeScriptWorker } from "./typescript-project";

const MARKUP = ["html", "vue", "svelte", "astro", "php", "xml", "handlebars"];
const STYLES = ["css", "scss", "less"];
const TAGS = new Set(
  (
    "a abbr address article aside audio b blockquote body br button canvas caption code col colgroup dd del details dialog div dl dt em fieldset figcaption figure " +
    "footer form h1 h2 h3 h4 h5 h6 head header hr html i iframe img input kbd label legend li link main map mark menu meta nav ol optgroup option output p picture pre " +
    "progress q s script section select small source span strong style sub summary sup svg table tbody td template textarea tfoot th thead time title tr u ul video"
  ).split(" "),
);
const OPERATORS = /[.#>+*[{(^!:]/;

/** Whether an abbreviation is meant as one, not just a word being typed. */
export function looksLikeEmmet(abbreviation: string, jsx: boolean): boolean {
  const name = /^[A-Za-z][\w-]*/.exec(abbreviation)?.[0] ?? "";
  if (!OPERATORS.test(abbreviation)) return TAGS.has(abbreviation) || (jsx && /^[A-Z]/.test(abbreviation));
  if (/^[.#[(!]/.test(abbreviation)) return abbreviation === "!" ? !jsx : abbreviation.length > 1;
  return TAGS.has(name) || /^[A-Z]/.test(name) || name.includes("-") || />|\*/.test(abbreviation);
}

async function suggest(model: monaco.editor.ITextModel, position: monaco.Position, type: "markup" | "stylesheet", syntax: string) {
  const line = model.getLineContent(position.lineNumber);
  const { default: expand, extract } = await import("emmet");
  const found = extract(line, position.column - 1, { type, lookAhead: false });
  if (!found) return null;
  const jsx = syntax === "jsx";
  if (type === "markup") {
    if (!looksLikeEmmet(found.abbreviation, jsx) || line[found.start - 1] === "<" || line[found.start - 1] === "/") return null;
  } else if (!/^[a-z!@-][\w#.:+!-]*$/i.test(found.abbreviation) || /:\s*\S*$/.test(line.slice(0, found.start))) return null;
  let body: string;
  try {
    body = expand(found.abbreviation, {
      type,
      syntax,
      options: {
        "output.field": (index, placeholder) => (placeholder ? `\${${index}:${placeholder}}` : `\${${index}}`),
        "output.selfClosingStyle": jsx || syntax === "xml" ? "xhtml" : "html",
        "jsx.enabled": jsx,
      },
    });
  } catch {
    return null;
  }
  if (!body || body === found.abbreviation) return null;
  const range = new monaco.Range(position.lineNumber, found.start + 1, position.lineNumber, found.end + 1);
  const shown = body.replace(/\$\{\d+(?::([^}]*))?\}/g, "$1");
  return {
    // A list that keeps typing `ul>li*3` alive must be asked again each time.
    incomplete: true,
    suggestions: [
      {
        label: { label: found.abbreviation, description: "Emmet" },
        kind: monaco.languages.CompletionItemKind.Snippet,
        insertText: body,
        insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
        filterText: found.abbreviation,
        documentation: { value: `\`\`\`${type === "markup" ? "html" : "css"}\n${shown}\n\`\`\`` },
        sortText: OPERATORS.test(found.abbreviation) ? "0" : "zz",
        range,
      },
    ],
  };
}

const TRIGGERS = [..."!.>*#+$[]{}()@-:0123456789"];
const NONE = { suggestions: [] };

export function registerEmmet() {
  for (const id of MARKUP) {
    monaco.languages.registerCompletionItemProvider(id, {
      triggerCharacters: TRIGGERS,
      provideCompletionItems: async (model, position) => {
        if (insideTag(model, position)) return NONE;
        return (await suggest(model, position, "markup", id === "xml" ? "xml" : "html")) ?? NONE;
      },
    });
  }
  for (const id of STYLES) {
    monaco.languages.registerCompletionItemProvider(id, {
      triggerCharacters: TRIGGERS,
      provideCompletionItems: async (model, position) => (await suggest(model, position, "stylesheet", id)) ?? NONE,
    });
  }
  for (const id of SCRIPT_LANGUAGES) {
    if (id === "typescript") continue;
    monaco.languages.registerCompletionItemProvider(id, {
      triggerCharacters: [">", "*", ".", "#", "+", "]", "}", ")"],
      provideCompletionItems: async (model, position) => {
        if (!isScriptLanguage(model.getLanguageId())) return NONE;
        // Only between JSX tags: `form.data` in code is not an abbreviation.
        const worker = await typeScriptWorker();
        if (!(await worker.isInJsxText(model.uri.toString(), model.getOffsetAt(position)).catch(() => false)) || model.isDisposed()) return NONE;
        return (await suggest(model, position, "markup", "jsx")) ?? NONE;
      },
    });
  }
}

/** In `<div cla|` (attributes), where abbreviations don't apply. */
function insideTag(model: monaco.editor.ITextModel, position: monaco.Position) {
  const from = Math.max(1, position.lineNumber - 20);
  const text = model.getValueInRange(new monaco.Range(from, 1, position.lineNumber, position.column));
  return /<[A-Za-z][^<>]*$/.test(text);
}

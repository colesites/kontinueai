// Completions for scripts: names in scope, members, JSX tags and props, import
// paths, and exports of other files and packages (the import is added when
// one is accepted).

import { monaco } from "./monaco";
import type { TypeScriptClient } from "./typescript-project";

type Entry = NonNullable<Awaited<ReturnType<TypeScriptClient["complete"]>>>["entries"][number];
type Item = monaco.languages.CompletionItem & { ts?: { uri: monaco.Uri; offset: number; entry: Entry } };

const Kind = monaco.languages.CompletionItemKind;
const KINDS: Record<string, monaco.languages.CompletionItemKind> = {
  keyword: Kind.Keyword,
  "primitive type": Kind.Keyword,
  function: Kind.Function,
  "local function": Kind.Function,
  method: Kind.Method,
  construct: Kind.Constructor,
  call: Kind.Function,
  class: Kind.Class,
  "local class": Kind.Class,
  interface: Kind.Interface,
  type: Kind.Interface,
  "type parameter": Kind.TypeParameter,
  enum: Kind.Enum,
  "enum member": Kind.EnumMember,
  module: Kind.Module,
  "external module name": Kind.Module,
  const: Kind.Constant,
  let: Kind.Variable,
  var: Kind.Variable,
  "local var": Kind.Variable,
  parameter: Kind.Variable,
  property: Kind.Field,
  getter: Kind.Property,
  setter: Kind.Property,
  alias: Kind.Reference,
  "JSX attribute": Kind.Property,
  directory: Kind.Folder,
  script: Kind.File,
  warning: Kind.Text,
  string: Kind.Constant,
};

const TRIGGERS = [".", '"', "'", "`", "/", "@", "<", "#", " "];

function formatOf(model: monaco.editor.ITextModel) {
  const { tabSize, indentSize, insertSpaces } = model.getOptions();
  return { tabSize, indentSize, convertTabsToSpaces: insertSpaces, insertSpaceAfterOpeningAndBeforeClosingNonemptyBraces: true };
}

/** A space only opens the list where a prop or an import name can go. */
function spaceIsUseful(before: string) {
  return /<[A-Za-z][\w.:-]*(?:\s[^<>]*)?\s$/.test(before) || /^\s*import\s$/.test(before);
}

/** Of the names that would add an import, the project's own come first. */
function importRank({ sortText, source, data }: Entry): string {
  if (!source) return sortText;
  return `${sortText}${data?.fileName && !data.fileName.includes("/node_modules/") ? "0" : "1"}`;
}

export function registerCompletions(language: string, worker: () => Promise<TypeScriptClient>) {
  const provider: monaco.languages.CompletionItemProvider = {
    triggerCharacters: TRIGGERS,
    async provideCompletionItems(model, position, context, token) {
      const trigger = context.triggerKind === monaco.languages.CompletionTriggerKind.TriggerCharacter ? context.triggerCharacter : undefined;
      const before = model.getLineContent(position.lineNumber).slice(0, position.column - 1);
      if (trigger === " " && !spaceIsUseful(before)) return { suggestions: [] };
      const word = model.getWordUntilPosition(position);
      const offset = model.getOffsetAt(position);
      const client = await worker();
      if (token.isCancellationRequested || model.isDisposed()) return { suggestions: [] };
      const result = await client.complete(model.uri.toString(), offset, trigger).catch(() => null);
      if (!result || token.isCancellationRequested || model.isDisposed()) return { suggestions: [] };
      const typed = new monaco.Range(position.lineNumber, word.startColumn, position.lineNumber, word.endColumn);
      const suggestions = result.entries.map((entry): Item => {
        const span = entry.replacementSpan;
        const optional = entry.kindModifiers?.includes("optional") && !entry.insertText;
        return {
          label: entry.from ? { label: entry.name, description: entry.from } : optional ? { label: `${entry.name}?` } : entry.name,
          kind: KINDS[entry.kind] ?? Kind.Property,
          insertText: entry.insertText ?? entry.name,
          // Whole-statement imports and `?.` access rewrite text before the cursor.
          filterText: entry.filterText ?? (span && entry.insertText ? model.getValueInRange(rangeOf(model, span)) + entry.name : entry.name),
          range: span ? rangeOf(model, span) : typed,
          sortText: importRank(entry),
          detail: entry.source && entry.from ? `Add import from "${entry.from}"` : undefined,
          tags: entry.kindModifiers?.includes("deprecated") ? [monaco.languages.CompletionItemTag.Deprecated] : undefined,
          commitCharacters: undefined,
          ts: { uri: model.uri, offset, entry },
        };
      });
      return { suggestions, incomplete: result.incomplete };
    },
    async resolveCompletionItem(item, token) {
      const ts = (item as Item).ts;
      const model = ts && monaco.editor.getModel(ts.uri);
      if (!ts || !model) return item;
      const client = await worker();
      if (token.isCancellationRequested) return item;
      const { entry, offset } = ts;
      const details = await client.completionDetails(model.uri.toString(), offset, entry.name, entry.source, entry.data, formatOf(model)).catch(() => null);
      if (!details || model.isDisposed()) return item;
      const tags = details.tags.map((tag) => `*@${tag.name}*${tag.text ? ` ${tag.text}` : ""}`);
      return {
        ...item,
        detail: details.action ? `${details.action}\n${details.detail}` : details.detail,
        documentation: { value: [details.documentation, ...tags].filter(Boolean).join("\n\n") },
        additionalTextEdits: details.edits.map((edit) => ({ range: rangeOf(model, edit.span), text: edit.newText })),
      };
    },
  };
  monaco.languages.registerCompletionItemProvider(language, provider);
}

function rangeOf(model: monaco.editor.ITextModel, span: { start: number; length: number }) {
  return monaco.Range.fromPositions(model.getPositionAt(span.start), model.getPositionAt(span.start + span.length));
}

// Closing a tag as you type `>` (or `</`), and renaming both ends of a tag
// together. Built in; VS Code needs two extensions for this.

import { monaco } from "./monaco";
import { isScriptLanguage, SCRIPT_LANGUAGES } from "./paths";
import { closingTagAfter, closingTagName, linkedNames } from "./tags";
import { typeScriptWorker } from "./typescript-project";
import { getEditorPrefs } from "./prefs";

const MARKUP = ["html", "vue", "svelte", "astro", "xml", "php", "handlebars", "razor", "mdx"];
const isXml = (language: string) => language === "xml" || language === "vue" || language === "svelte" || language === "astro" || language === "mdx";
const TAG_NAME = /[\w.:$-]+/;
const MAX_LENGTH = 1_000_000;

export function attachAutoCloseTag(editor: monaco.editor.ICodeEditor): monaco.IDisposable {
  const insert = (model: monaco.editor.ITextModel, version: number, offset: number, text: string) => {
    if (editor.getModel() !== model || model.getVersionId() !== version) return;
    const at = model.getPositionAt(offset);
    const cursor = editor.getPosition();
    if (!cursor || !cursor.equals(at)) return;
    editor.executeEdits("autoCloseTag", [{ range: monaco.Range.fromPositions(at), text }], [new monaco.Selection(at.lineNumber, at.column, at.lineNumber, at.column)]);
  };

  return editor.onDidChangeModelContent((event) => {
    const model = editor.getModel();
    if (!model || event.isUndoing || event.isRedoing || event.isFlush || event.changes.length !== 1 || !getEditorPrefs().autoCloseTags) return;
    if ((editor.getSelections()?.length ?? 1) > 1 || model.getValueLength() > MAX_LENGTH) return;
    const [change] = event.changes;
    if (change.text !== ">" && change.text !== "/") return;
    const language = model.getLanguageId();
    const offset = change.rangeOffset + 1;
    const version = model.getVersionId();
    if (MARKUP.includes(language)) {
      const text = model.getValue();
      if (change.text === ">") {
        const closing = closingTagAfter(text, offset, isXml(language));
        // The cursor moves after this event, so insert once it has.
        if (closing) queueMicrotask(() => insert(model, version, offset, closing));
      } else {
        const name = closingTagName(text, offset, isXml(language));
        if (name) {
          queueMicrotask(() => {
            insert(model, version, offset, name);
            if (model.getVersionId() !== version) editor.setPosition(model.getPositionAt(offset + name.length));
          });
        }
      }
      return;
    }
    if (change.text === ">" && isScriptLanguage(language)) {
      void typeScriptWorker()
        .then((worker) => worker.closingTag(model.uri.toString(), offset))
        .then((closing) => {
          if (closing && !model.isDisposed()) insert(model, version, offset, closing);
        })
        .catch(() => {});
    }
  });
}

export function registerTagRenaming() {
  for (const id of MARKUP) {
    monaco.languages.registerLinkedEditingRangeProvider(id, {
      provideLinkedEditingRanges(model, position) {
        if (model.getValueLength() > MAX_LENGTH) return null;
        const names = linkedNames(model.getValue(), model.getOffsetAt(position), isXml(id));
        if (!names) return null;
        const ranges = names.map((name) => monaco.Range.fromPositions(model.getPositionAt(name.start), model.getPositionAt(name.end)));
        return { ranges, wordPattern: TAG_NAME };
      },
    });
  }
  for (const id of SCRIPT_LANGUAGES) {
    monaco.languages.registerLinkedEditingRangeProvider(id, {
      async provideLinkedEditingRanges(model, position, token) {
        const worker = await typeScriptWorker();
        const linked = await worker.linkedRanges(model.uri.toString(), model.getOffsetAt(position)).catch(() => null);
        if (!linked || token.isCancellationRequested || model.isDisposed()) return null;
        return {
          ranges: linked.ranges.map((range) => monaco.Range.fromPositions(model.getPositionAt(range.start), model.getPositionAt(range.start + range.length))),
          wordPattern: TAG_NAME,
        };
      },
    });
  }
}

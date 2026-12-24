// The editor's TypeScript worker: the project engine (./ts-engine.ts) behind
// the calls Monaco's TypeScript providers make. Files are named by URI on the
// outside and by plain path on the inside.

import { URI } from "monaco-editor/base/common/uri";
import { initialize } from "monaco-editor/internal/common/initialize";
import { libFileMap } from "monaco-editor/languages/features/typescript/lib/lib";
import { typescript } from "monaco-editor/languages/features/typescript/lib/typescriptServices";
import type * as TS from "typescript";
import { Disk } from "./ts-disk";
import { appDisk, diskWorks, type DiskAccess } from "./ts-disk-app";
import { Engine, type OpenFile } from "./ts-engine";

const ts = typescript as typeof TS;

type MirrorModel = OpenFile & { uri: URI };
type Context = { getMirrorModels(): MirrorModel[] };
export type WorkerSetup = { access: DiskAccess; caseSensitive: boolean };
export type DiskChange = { paths: string[]; structure: boolean; packages: boolean; overflow: boolean };

const PREFERENCES: TS.UserPreferences = {
  includeCompletionsForModuleExports: true,
  includeCompletionsForImportStatements: true,
  includeCompletionsWithInsertText: true,
  includeCompletionsWithSnippetText: false,
  includeAutomaticOptionalChainCompletions: true,
  includeCompletionsWithObjectLiteralMethodSnippets: false,
  allowIncompleteCompletions: true,
  importModuleSpecifierPreference: "shortest",
  jsxAttributeCompletionStyle: "none",
  quotePreference: "auto",
  providePrefixAndSuffixTextForRename: true,
  allowRenameOfImportPath: false,
};
const MAX_COMPLETIONS = 1500;
/** How long the first list may wait for the rest of the project to load. */
const LOAD_MS = 600;

/** "/C:/x" is how a Windows path looks inside a URI. */
function toPath(uri: string): string | null {
  const parsed = URI.parse(uri);
  if (parsed.scheme !== "file") return null;
  return /^\/[A-Za-z]:/.test(parsed.path) ? parsed.path.slice(1) : parsed.path;
}
const toUri = (path: string) => URI.file(path).toString();

const text = (parts: readonly { text: string }[] | undefined) => (parts ?? []).map((part) => part.text).join("");

/** Results can hold whole syntax trees; keep what an editor needs, by URI. */
function plain<T extends { fileName: string }>(items: readonly T[] | undefined) {
  return items?.map((item) => ({ ...item, fileName: toUri(item.fileName) }));
}

type PlainDiagnostic = {
  start: number | undefined;
  length: number | undefined;
  category: number;
  code: number;
  messageText: string | TS.DiagnosticMessageChain;
  reportsUnnecessary?: unknown;
  reportsDeprecated?: unknown;
  file?: { fileName: string };
  relatedInformation?: PlainDiagnostic[];
};

function plainDiagnostic(diagnostic: TS.DiagnosticRelatedInformation & Partial<TS.Diagnostic>): PlainDiagnostic {
  return {
    start: diagnostic.start,
    length: diagnostic.length,
    category: diagnostic.category,
    code: diagnostic.code,
    messageText: diagnostic.messageText,
    reportsUnnecessary: diagnostic.reportsUnnecessary,
    reportsDeprecated: diagnostic.reportsDeprecated,
    file: diagnostic.file ? { fileName: toUri(diagnostic.file.fileName) } : undefined,
    relatedInformation: diagnostic.relatedInformation?.map(plainDiagnostic),
  };
}

export class KontinueTypeScriptWorker {
  private readonly engine: Engine;
  private readonly usable: boolean;

  constructor(
    private readonly context: Context,
    setup: WorkerSetup,
  ) {
    this.usable = diskWorks(setup.access);
    const kinds: Record<string, TS.ScriptKind> = { ts: 3, mts: 3, cts: 3, tsx: 4, js: 2, mjs: 2, cjs: 2, jsx: 2, json: 6 };
    this.engine = new Engine(
      ts,
      new Disk(appDisk(setup.access), setup.caseSensitive),
      { get: (path) => this.openFiles().get(path), paths: () => [...this.openFiles().keys()] },
      libFileMap,
      // JSX is allowed in plain .js files, as in VS Code.
      (path) => kinds[path.slice(path.lastIndexOf(".") + 1).toLowerCase()] ?? 3,
    );
  }

  private opened: { models: MirrorModel[]; byPath: Map<string, MirrorModel> } | null = null;

  private openFiles(): Map<string, MirrorModel> {
    const models = this.context.getMirrorModels();
    const last = this.opened;
    if (last && last.models.length === models.length && last.models.every((model, i) => model === models[i])) return last.byPath;
    const byPath = new Map<string, MirrorModel>();
    for (const model of models) {
      const path = toPath(model.uri.toString());
      if (path) byPath.set(path, model);
    }
    this.opened = { models, byPath };
    return byPath;
  }

  /** Ask the language service that owns the file; null for files it can't know. */
  private ask<T>(uri: string, question: (service: TS.LanguageService, path: string) => T, wholeProject = false): T | null {
    if (!this.usable) return null;
    const path = toPath(uri);
    if (!path || !this.openFiles().has(path)) return null;
    const project = this.engine.projectFor(path);
    if (wholeProject) project.loadMore(true);
    else this.finishSoon();
    project.refreshExports();
    return question(project.service, path);
  }

  private finishing: ReturnType<typeof setTimeout> | undefined;

  /**
   * Once the first answers are out and typing pauses, load the rest of the
   * project, in steps so a request never waits for all of it.
   */
  private finishSoon(delay = 500) {
    clearTimeout(this.finishing);
    this.finishing = setTimeout(() => {
      if (this.engine.loadMore()) this.finishSoon(150);
    }, delay);
  }

  /** False when the disk can't be read; checks stay off rather than wrong. */
  async isUsable() {
    return this.usable;
  }

  async diskChanged(change: DiskChange) {
    this.engine.changed(change);
  }

  async getFileText(uri: string): Promise<string | null> {
    const path = toPath(uri);
    if (!path) return null;
    return libFileMap[path.replace(/^\/__kontinue_lib__\//, "")] ?? this.engine.disk.readFile(path) ?? null;
  }

  // Diagnostics

  async getSyntacticDiagnostics(uri: string) {
    return this.ask(uri, (service, path) => service.getSyntacticDiagnostics(path).map(plainDiagnostic)) ?? [];
  }

  async getSemanticDiagnostics(uri: string) {
    return this.ask(uri, (service, path) => service.getSemanticDiagnostics(path).map(plainDiagnostic)) ?? [];
  }

  async getSuggestionDiagnostics(uri: string) {
    return this.ask(uri, (service, path) => service.getSuggestionDiagnostics(path).map(plainDiagnostic)) ?? [];
  }

  // Completions

  async complete(uri: string, position: number, trigger: string | undefined) {
    // Names from the project's other files are offered too, so they have to be
    // loaded first. Not after a dot: members come from what's imported already.
    let complete = true;
    const path = toPath(uri);
    const before = path ? this.openFiles().get(path)?.getText().slice(Math.max(0, position - 80), position) : undefined;
    if (this.usable && path && before !== undefined && !/\.\s*[\w$]*$/.test(before)) complete = this.engine.projectFor(path).loadWithin(LOAD_MS);
    return this.ask(uri, (service, path) => {
      const info = service.getCompletionsAtPosition(path, position, {
        ...PREFERENCES,
        triggerCharacter: trigger as TS.CompletionsTriggerCharacter | undefined,
        triggerKind: trigger ? ts.CompletionTriggerKind.TriggerCharacter : ts.CompletionTriggerKind.Invoked,
      });
      if (!info) return null;
      return {
        incomplete: !complete || Boolean(info.isIncomplete) || info.entries.length > MAX_COMPLETIONS,
        member: info.isMemberCompletion,
        entries: info.entries.slice(0, MAX_COMPLETIONS).map((entry) => ({
          name: entry.name,
          kind: entry.kind,
          kindModifiers: entry.kindModifiers,
          sortText: entry.sortText,
          insertText: entry.insertText,
          filterText: entry.filterText,
          replacementSpan: entry.replacementSpan,
          source: entry.source,
          from: entry.data?.moduleSpecifier ?? (entry.sourceDisplay ? text(entry.sourceDisplay) : undefined),
          data: entry.data,
        })),
      };
    });
  }

  async completionDetails(uri: string, position: number, name: string, source: string | undefined, data: TS.CompletionEntryData | undefined, format: TS.FormatCodeSettings) {
    return this.ask(uri, (service, path) => {
      const details = service.getCompletionEntryDetails(path, position, name, format, source, PREFERENCES, data);
      if (!details) return null;
      return {
        detail: text(details.displayParts),
        documentation: text(details.documentation),
        tags: details.tags?.map((tag) => ({ name: tag.name, text: text(tag.text) })) ?? [],
        action: details.codeActions?.[0]?.description,
        // Edits to this file only (the import line).
        edits: (details.codeActions ?? []).flatMap((action) =>
          action.changes.filter((change) => change.fileName === path).flatMap((change) => change.textChanges),
        ),
      };
    });
  }

  // Tags

  async closingTag(uri: string, position: number): Promise<string | null> {
    return this.ask(uri, (service, path) => service.getJsxClosingTagAtPosition(path, position)?.newText ?? null);
  }

  async linkedRanges(uri: string, position: number) {
    return this.ask(uri, (service, path) => service.getLinkedEditingRangeAtPosition(path, position) ?? null);
  }

  /** Between JSX tags, where typed text is content rather than code. */
  async isInJsxText(uri: string, position: number): Promise<boolean> {
    const inside = (ts as unknown as { isInsideJsxElement(file: TS.SourceFile, position: number): boolean }).isInsideJsxElement;
    return (
      this.ask(uri, (service, path) => {
        const file = service.getProgram()?.getSourceFile(path);
        return file ? inside(file, position) : false;
      }) ?? false
    );
  }

  // Edits

  async organizeImports(uri: string, format: TS.FormatCodeSettings) {
    return (
      this.ask(uri, (service, path) =>
        service
          .organizeImports({ type: "file", fileName: path }, format, PREFERENCES)
          .filter((change) => change.fileName === path)
          .flatMap((change) => change.textChanges),
      ) ?? []
    );
  }

  async getCodeFixesAtPosition(uri: string, start: number, end: number, codes: number[], format: TS.FormatCodeSettings) {
    return (
      this.ask(uri, (service, path) => {
        try {
          return service.getCodeFixesAtPosition(path, start, end, codes, format, PREFERENCES).map((fix) => ({
            description: fix.description,
            fixName: fix.fixName,
            changes: fix.changes.map((change) => ({ fileName: toUri(change.fileName), textChanges: change.textChanges })),
          }));
        } catch {
          return [];
        }
      }) ?? []
    );
  }

  async getFormattingEditsForRange(uri: string, start: number, end: number, format: TS.FormatCodeSettings) {
    return this.ask(uri, (service, path) => service.getFormattingEditsForRange(path, start, end, format)) ?? [];
  }

  async getFormattingEditsAfterKeystroke(uri: string, position: number, key: string, format: TS.FormatCodeSettings) {
    return this.ask(uri, (service, path) => service.getFormattingEditsAfterKeystroke(path, position, key, format)) ?? [];
  }

  // Reading code

  async getSignatureHelpItems(uri: string, position: number, options: TS.SignatureHelpItemsOptions | undefined) {
    return this.ask(uri, (service, path) => service.getSignatureHelpItems(path, position, options));
  }

  async getQuickInfoAtPosition(uri: string, position: number) {
    return this.ask(uri, (service, path) => service.getQuickInfoAtPosition(path, position));
  }

  async getDocumentHighlights(uri: string, position: number) {
    return this.ask(uri, (service, path) => plain(service.getDocumentHighlights(path, position, [path])));
  }

  async getDefinitionAtPosition(uri: string, position: number) {
    return this.ask(uri, (service, path) => plain(service.getDefinitionAtPosition(path, position)));
  }

  async getReferencesAtPosition(uri: string, position: number) {
    return this.ask(uri, (service, path) => plain(service.getReferencesAtPosition(path, position)), true);
  }

  async getNavigationTree(uri: string) {
    return this.ask(uri, (service, path) => service.getNavigationTree(path));
  }

  async getRenameInfo(uri: string, position: number) {
    return this.ask(uri, (service, path) => service.getRenameInfo(path, position, PREFERENCES)) ?? { canRename: false, localizedErrorMessage: "You can't rename this." };
  }

  async findRenameLocations(uri: string, position: number, strings: boolean, comments: boolean) {
    return this.ask(uri, (service, path) =>
      plain(service.findRenameLocations(path, position, strings, comments, PREFERENCES))?.filter((place) => !place.fileName.includes("/node_modules/")),
      true,
    );
  }

  async provideInlayHints(uri: string, start: number, end: number) {
    return (
      this.ask(uri, (service, path) => {
        try {
          return service.provideInlayHints(path, { start, length: end - start }, { includeInlayParameterNameHints: "literals" });
        } catch {
          return [];
        }
      }) ?? []
    );
  }
}

self.onmessage = () => {
  initialize((context: unknown, setup: unknown) => new KontinueTypeScriptWorker(context as Context, setup as WorkerSetup));
};

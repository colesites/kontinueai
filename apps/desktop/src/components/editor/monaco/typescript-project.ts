// TypeScript and JavaScript in the editor: one worker (./ts.worker.ts) that
// knows the real project on disk, wired to Monaco's language features.

import { invoke } from "@tauri-apps/api/core";
import { createWebWorker } from "monaco-editor/internal/common/workers";
import * as tsMode from "monaco-editor/languages/features/typescript/tsMode";
import { onProjectChanged } from "@/lib/project-watch";
import { isMac } from "@/lib/kode-keybindings";
import { monaco, newTypeScriptWorker, typescript } from "./monaco";
import { fileUri, isScriptLanguage, SCRIPT_LANGUAGES } from "./paths";
import { registerCompletions } from "./ts-completions";
import type { DiskChange, KontinueTypeScriptWorker, WorkerSetup } from "./ts.worker";

type Remote<T> = { [K in keyof T]: T[K] extends (...args: infer A) => Promise<infer R> ? (...args: A) => Promise<R> : never };
export type TypeScriptClient = Remote<Omit<KontinueTypeScriptWorker, never>>;

const isWindows = navigator.userAgent.includes("Windows");

// ---------------------------------------------------------------------------
// The worker

type Handle = { getProxy(): Promise<TypeScriptClient>; withSyncedResources(uris: monaco.Uri[]): Promise<TypeScriptClient>; dispose(): void };

let handle: Promise<Handle> | null = null;

function start(): Promise<Handle> {
  handle ??= (async () => {
    const token = await invoke<string>("editor_fs_token");
    // Windows serves custom schemes over http (like Tauri's own pages).
    const setup: WorkerSetup = {
      access: { base: isWindows ? "http://kontinuefs.localhost" : "kontinuefs://localhost", token },
      caseSensitive: !isMac && !isWindows,
    };
    return createWebWorker({ moduleId: "kontinue/ts", label: "typescript", createWorker: newTypeScriptWorker, keepIdleModels: true, createData: setup }) as unknown as Handle;
  })();
  handle.catch(() => (handle = null));
  return handle;
}

/** The worker, holding the current text of every open script. */
export async function typeScriptWorker(): Promise<TypeScriptClient> {
  const worker = await start();
  const open = monaco.editor.getModels().filter((model) => isScriptLanguage(model.getLanguageId()) || model.uri.path.endsWith(".json"));
  return worker.withSyncedResources(open.filter((model) => model.uri.scheme === "file").map((model) => model.uri));
}

// ---------------------------------------------------------------------------
// Files that aren't open: definitions in packages, references elsewhere

/** Read-only copies made to show a definition or list references. */
const borrowed = new Set<monaco.editor.ITextModel>();

class ProjectFiles extends tsMode.LibFiles {
  override async fetchLibFilesIfNecessary(uris: Array<monaco.Uri | null>) {
    const missing = [...new Map(uris.filter((uri) => uri !== null).map((uri) => [uri.toString(), uri])).values()].filter((uri) => !monaco.editor.getModel(uri));
    if (!missing.length) return;
    const worker = await typeScriptWorker();
    await Promise.all(
      missing.slice(0, 400).map(async (uri) => {
        const text = await worker.getFileText(uri.toString());
        if (text === null || monaco.editor.getModel(uri)) return;
        borrowed.add(monaco.editor.createModel(text, /\.[jt]sx$/.test(uri.path) ? "typescriptreact" : "typescript", uri));
      }),
    );
  }

  override getOrCreateModel(fileName: string) {
    return monaco.editor.getModel(monaco.Uri.parse(fileName));
  }
}

class ProjectRename extends tsMode.RenameAdapter {
  constructor(
    private readonly files: ProjectFiles,
    worker: () => Promise<TypeScriptClient>,
  ) {
    super(files, worker);
  }

  override provideRenameEdits = async (model: monaco.editor.ITextModel, position: monaco.Position, newName: string, _token: monaco.CancellationToken) => {
    const worker = await typeScriptWorker();
    const uri = model.uri.toString();
    const offset = model.getOffsetAt(position);
    const info = await worker.getRenameInfo(uri, offset);
    if (!info.canRename) return { edits: [], rejectReason: "localizedErrorMessage" in info ? info.localizedErrorMessage : undefined };
    const places = (await worker.findRenameLocations(uri, offset, false, false)) ?? [];
    await this.files.fetchLibFilesIfNecessary(places.map((place) => monaco.Uri.parse(place.fileName)));
    const edits: monaco.languages.IWorkspaceTextEdit[] = [];
    for (const place of places) {
      const target = this.files.getOrCreateModel(place.fileName);
      if (!target) continue;
      // A renamed file must be saved even though no tab shows it.
      if (borrowed.has(target)) saveAfterRename(target);
      edits.push({
        resource: target.uri,
        versionId: undefined,
        textEdit: { range: rangeOf(target, place.textSpan), text: `${place.prefixText ?? ""}${newName}${place.suffixText ?? ""}` },
      });
    }
    return { edits };
  };

  resolveRenameLocation = async (model: monaco.editor.ITextModel, position: monaco.Position) => {
    const worker = await typeScriptWorker();
    const info = await worker.getRenameInfo(model.uri.toString(), model.getOffsetAt(position));
    const word = model.getWordAtPosition(position);
    const here = new monaco.Range(position.lineNumber, position.column, position.lineNumber, position.column);
    if (!info.canRename) return { range: here, text: "", rejectReason: ("localizedErrorMessage" in info && info.localizedErrorMessage) || "You can't rename this." };
    return { range: "triggerSpan" in info ? rangeOf(model, info.triggerSpan) : here, text: "displayName" in info ? info.displayName : (word?.word ?? "") };
  };
}

function rangeOf(model: monaco.editor.ITextModel, span: { start: number; length: number }) {
  return monaco.Range.fromPositions(model.getPositionAt(span.start), model.getPositionAt(span.start + span.length));
}

let writeOther: ((uri: monaco.Uri, text: string) => Promise<void>) | null = null;

/** How files changed by a project-wide rename are written when not open. */
export function setBackgroundWriter(write: (uri: monaco.Uri, text: string) => Promise<void>) {
  writeOther = write;
}

function saveAfterRename(model: monaco.editor.ITextModel) {
  const waiting = model.onDidChangeContent(() => {
    waiting.dispose();
    // After every edit of this rename has been applied.
    queueMicrotask(() => {
      if (!model.isDisposed()) void writeOther?.(model.uri, model.getValue()).catch((error) => console.error("Rename", error));
    });
  });
  window.setTimeout(() => waiting.dispose(), 15_000);
}

/** The editor is opening a file that was borrowed: it owns the model now. */
export function claimModel(model: monaco.editor.ITextModel): boolean {
  return borrowed.delete(model);
}

// ---------------------------------------------------------------------------
// Diagnostics

const recheck = new monaco.Emitter<void>();
let semantic = true;

const diagnosticSettings = {
  getDiagnosticsOptions: () => ({ onlyVisible: true, noSyntaxValidation: false, noSemanticValidation: !semantic, noSuggestionDiagnostics: !semantic }),
  onDidChange: recheck.event,
  onDidExtraLibsChange: recheck.event,
};

let recheckTimer: number | undefined;
function recheckSoon(delay: number) {
  window.clearTimeout(recheckTimer);
  recheckTimer = window.setTimeout(() => recheck.fire(), delay);
}

async function diskChanged(change: DiskChange) {
  if (!handle) return;
  const worker = await (await handle).getProxy();
  await worker.diskChanged(change);
  for (const model of borrowed) {
    if (model.isAttachedToEditor()) continue;
    borrowed.delete(model);
    model.dispose();
  }
  recheckSoon(60);
}

// ---------------------------------------------------------------------------
// Setup

let done = false;

export function setupTypeScript() {
  if (done) return;
  done = true;
  // Monaco's own TypeScript service stays off: it can't see the disk.
  const off = {
    completionItems: false,
    hovers: false,
    documentSymbols: false,
    definitions: false,
    references: false,
    documentHighlights: false,
    rename: false,
    diagnostics: false,
    documentRangeFormattingEdits: false,
    signatureHelp: false,
    onTypeFormattingEdits: false,
    codeActions: false,
    inlayHints: false,
  };
  typescript.typescriptDefaults.setModeConfiguration(off);
  typescript.javascriptDefaults.setModeConfiguration(off);

  const worker = typeScriptWorker;
  const files = new ProjectFiles(worker);
  for (const id of SCRIPT_LANGUAGES) {
    monaco.languages.registerSignatureHelpProvider(id, new tsMode.SignatureHelpAdapter(worker));
    monaco.languages.registerHoverProvider(id, new tsMode.QuickInfoAdapter(worker));
    monaco.languages.registerDocumentHighlightProvider(id, new tsMode.DocumentHighlightAdapter(worker));
    monaco.languages.registerDefinitionProvider(id, new tsMode.DefinitionAdapter(files, worker));
    monaco.languages.registerReferenceProvider(id, new tsMode.ReferenceAdapter(files, worker));
    monaco.languages.registerDocumentSymbolProvider(id, new tsMode.OutlineAdapter(worker));
    monaco.languages.registerRenameProvider(id, new ProjectRename(files, worker));
    monaco.languages.registerOnTypeFormattingEditProvider(id, new tsMode.FormatOnTypeAdapter(worker));
    monaco.languages.registerCodeActionProvider(id, new tsMode.CodeActionAdaptor(worker));
    monaco.languages.registerInlayHintsProvider(id, new tsMode.InlayHintsAdapter(worker));
    registerCompletions(id, worker);
    new tsMode.DiagnosticsAdapter(files, diagnosticSettings, id, worker);
  }

  void start()
    .then((ready) => ready.getProxy())
    .then((client) => client.isUsable())
    .catch(() => false)
    .then((usable) => {
      if (usable) return;
      // Without the disk every import would look missing: check syntax only.
      semantic = false;
      recheck.fire();
    });

  onProjectChanged((change) => {
    const prefix = change.root.replace(/\\/g, "/").replace(/\/$/, "");
    void diskChanged({ ...change, paths: change.paths.map((path) => `${prefix}/${path}`) });
  });
  // Checking a file also depends on the other files being edited.
  monaco.editor.onDidCreateModel((model) => {
    model.onDidChangeContent(() => {
      if (isScriptLanguage(model.getLanguageId())) recheckOthers(model);
    });
  });
}

let othersTimer: number | undefined;
function recheckOthers(changed: monaco.editor.ITextModel) {
  const visible = monaco.editor.getModels().filter((model) => model !== changed && model.isAttachedToEditor() && isScriptLanguage(model.getLanguageId()));
  if (!visible.length) return;
  window.clearTimeout(othersTimer);
  othersTimer = window.setTimeout(() => recheck.fire(), 1200);
}

export async function organizeImports(editor: monaco.editor.ICodeEditor) {
  const model = editor.getModel();
  if (!model || !isScriptLanguage(model.getLanguageId())) return;
  const worker = await typeScriptWorker();
  const version = model.getVersionId();
  const { tabSize, indentSize, insertSpaces } = model.getOptions();
  const edits = await worker.organizeImports(model.uri.toString(), { tabSize, indentSize, convertTabsToSpaces: insertSpaces });
  if (model.isDisposed() || model.getVersionId() !== version || !edits.length) return;
  editor.pushUndoStop();
  editor.executeEdits("organizeImports", edits.map((edit) => ({ range: rangeOf(model, edit.span), text: edit.newText })));
  editor.pushUndoStop();
}

export { fileUri, isScriptLanguage };

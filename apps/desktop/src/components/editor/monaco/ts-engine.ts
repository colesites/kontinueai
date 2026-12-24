// TypeScript for the open project, run the way VS Code runs it: each file
// belongs to the nearest tsconfig/jsconfig, that config is read by TypeScript
// itself, and imports are resolved against the real disk. Nothing is guessed,
// so linked stores (Bun, pnpm), hoisted monorepos, `exports` maps and packages
// installed a second ago all resolve like they do in `tsc`.
//
// Runs in the worker (./ts.worker.ts); has no Monaco or browser dependency so
// it can be tested against real projects.

import type * as TS from "typescript";
import { basename, dirname, type Disk } from "./ts-disk";

/** Parts of the compiler that ship with it but aren't in its public types. */
type Compiler = typeof TS & {
  matchFiles(
    path: string,
    extensions: readonly string[] | undefined,
    excludes: readonly string[] | undefined,
    includes: readonly string[] | undefined,
    caseSensitive: boolean,
    cwd: string,
    depth: number | undefined,
    entries: (path: string) => { files: string[]; directories: string[] },
    realpath: (path: string) => string,
  ): string[];
  createCacheableExportInfoMap(host: object): ExportMap;
  getPackageJsonInfo(dir: string, onlyRecordFailures: boolean, state: unknown): unknown;
  getTemporaryModuleResolutionState(cache: unknown, host: unknown, options: TS.CompilerOptions): unknown;
  getEntrypointsFromPackageJsonInfo(info: unknown, options: TS.CompilerOptions, host: unknown, cache: unknown): string[] | false | undefined;
};

/** What every module exports, kept between completions (building it is slow). */
type ExportMap = {
  isEmpty(): boolean;
  clear(): void;
  releaseSymbols(): void;
  onFileChanged(before: TS.SourceFile, after: TS.SourceFile, typeAcquisition: boolean): boolean;
};

/** An open editor's text, which wins over what's on disk. */
export type OpenFile = { version: number; getText(): string };
export type OpenFiles = { get(path: string): OpenFile | undefined; paths(): string[] };

const LIB_DIR = "/__kontinue_lib__";
const SCRIPT = /\.[cm]?[jt]sx?$/i;
const MAX_ROOT_FILES = 6000;
const FIRST_STEP = 60;
/** Packages offered for auto-import before being imported anywhere. */
const MAX_IMPORTABLE_PACKAGES = 80;
const MAX_IMPORTABLE_FILES = 600;

export function isLibPath(path: string) {
  return path.startsWith(`${LIB_DIR}/`);
}

class Project {
  readonly service: TS.LanguageService;
  options: TS.CompilerOptions = {};
  private roots = new Set<string>();
  /** What the first check needs: open files plus declarations that apply everywhere. */
  private ambient = new Set<string>();
  private partial = new Set<string>();
  /** How many of the project's files are part of the program so far. */
  private loaded = 0;
  private signature = "";
  /** Imports must be looked up again (files or packages came or went). */
  private stale = false;
  private importable: { service: TS.LanguageService; files: string[] } | null = null;
  readonly extra = new Set<string>();

  constructor(
    private readonly engine: Engine,
    /** The config file, or null for files outside any project. */
    readonly config: string | null,
    readonly dir: string,
  ) {
    this.reload();
    this.service = engine.ts.createLanguageService(this.host(() => this.rootFiles(), () => this.options, true), engine.registry);
  }

  private rootFiles() {
    const base = this.included;
    const open = this.engine.open.paths().filter((path) => !base.has(path) && (this.extra.has(path) || this.roots.has(path)));
    return [...base, ...open];
  }

  private get included(): Set<string> {
    return this.loaded >= this.roots.size ? this.roots : this.partial;
  }

  /**
   * Load more of the project than what the open files import. Checking a file
   * doesn't need it; finding references, renaming and importing from the rest
   * of the project do. False when everything is loaded.
   */
  loadMore(all = false): boolean {
    if (this.loaded >= this.roots.size) return false;
    this.loaded = all ? this.roots.size : Math.max(FIRST_STEP, Math.ceil(this.loaded * 2.5));
    // Components first: they're what is imported most.
    const files = [...this.roots].sort((a, b) => Number(b.includes("/components/")) - Number(a.includes("/components/")));
    this.partial = new Set([...this.ambient, ...files.slice(0, this.loaded)]);
    return true;
  }

  /** Load as much as fits in `ms`. True when nothing is left to load. */
  loadWithin(ms: number): boolean {
    const end = performance.now() + ms;
    while (this.loadMore()) {
      this.service.getProgram();
      if (performance.now() >= end) break;
    }
    return this.loaded >= this.roots.size;
  }

  owns(path: string) {
    return this.roots.has(path);
  }

  /** Read the config again: which files it covers and how they're compiled. */
  reload() {
    const { ts, disk } = this.engine;
    let options: TS.CompilerOptions;
    let files: string[] = [];
    if (this.config) {
      const parsed = this.engine.parse(this.config);
      options = { ...parsed.options };
      files = parsed.fileNames;
    } else {
      options = {
        target: ts.ScriptTarget.ESNext,
        module: ts.ModuleKind.ESNext,
        moduleResolution: ts.ModuleResolutionKind.Bundler,
        jsx: ts.JsxEmit.ReactJSX,
        allowJs: true,
        esModuleInterop: true,
        resolveJsonModule: true,
        allowImportingTsExtensions: true,
      };
    }
    options.noEmit = true;
    options.allowNonTsExtensions = true;
    // Only about writing files, and they'd be reported on every file.
    for (const key of ["composite", "incremental", "tsBuildInfoFile", "declaration", "declarationMap", "emitDeclarationOnly", "outDir", "outFile", "rootDir"]) {
      delete options[key];
    }
    if (this.config && basename(this.config) === "jsconfig.json") options.allowJs = true;
    this.options = options;
    if (files.length > MAX_ROOT_FILES) files = files.slice(0, MAX_ROOT_FILES);
    disk.prefetch(files);
    this.roots = new Set(files);
    this.ambient = new Set(files.filter((path) => /\.d\.[cm]?ts$/i.test(path) || /\bdeclare\s+(global|module)\b/.test(disk.readFile(path) ?? "")));
    const loaded = this.loaded;
    this.loaded = 0;
    if (loaded >= this.roots.size) this.loaded = this.roots.size;
    else if (loaded) {
      this.loaded = Math.floor(loaded / 2.5);
      this.loadMore();
    } else this.partial = this.ambient;
    const signature = JSON.stringify(options);
    const changed = signature !== this.signature;
    this.signature = signature;
    this.stale = true;
    return changed;
  }

  dropImportable() {
    this.importable?.service.dispose();
    this.importable = null;
    this.exportMap?.clear();
  }

  program() {
    return this.service.getProgram();
  }

  /** Bring the program up to date; call before asking the service anything. */
  sync() {
    if (!this.stale) return;
    this.service.getProgram();
    this.stale = false;
  }

  dispose() {
    this.dropImportable();
    this.service.dispose();
  }

  private host(roots: () => string[], options: () => TS.CompilerOptions, main: boolean): TS.LanguageServiceHost {
    const { ts, disk, open, libs } = this.engine;
    const read = (path: string) => {
      if (isLibPath(path)) return libs[basename(path)];
      return open.get(path)?.getText() ?? disk.readFile(path);
    };
    const host = {
      getCompilationSettings: options,
      getScriptFileNames: roots,
      getProjectVersion: undefined,
      getScriptVersion: (path: string) => {
        if (isLibPath(path)) return "lib";
        const file = open.get(path);
        return file ? `open${file.version}` : disk.version(path);
      },
      getScriptSnapshot: (path: string) => {
        const text = read(path);
        return text === undefined ? undefined : ts.ScriptSnapshot.fromString(text);
      },
      getScriptKind: (path: string) => this.engine.kindOf(path),
      getCurrentDirectory: () => this.dir,
      getDefaultLibFileName: (settings: TS.CompilerOptions) => `${LIB_DIR}/${ts.getDefaultLibFileName(settings)}`,
      useCaseSensitiveFileNames: () => disk.caseSensitive,
      readFile: read,
      fileExists: (path: string) => (isLibPath(path) ? basename(path) in libs : open.get(path) !== undefined || disk.fileExists(path)),
      directoryExists: (path: string) => path === LIB_DIR || disk.directoryExists(path),
      getDirectories: (path: string) => disk.getDirectories(path),
      readDirectory: this.engine.readDirectory,
      realpath: (path: string) => (isLibPath(path) ? path : disk.realpath(path)),
      hasInvalidatedResolutions: () => this.stale,
      hasChangedAutomaticTypeDirectiveNames: () => this.stale,
      // Lets completions offer packages this project has but doesn't use yet.
      getPackageJsonAutoImportProvider: () => (main ? this.importableProgram() : undefined),
      getCachedExportInfoMap: main ? () => this.exports() : undefined,
    };
    return host as unknown as TS.LanguageServiceHost;
  }

  private exportMap: ExportMap | null = null;
  private exportMapProgram: TS.Program | undefined;

  /** The export list, brought in line with the program completions will use. */
  private exports(): ExportMap {
    this.exportMap ??= (this.engine.ts as Compiler).createCacheableExportInfoMap({
      getCurrentProgram: () => this.program(),
      getPackageJsonAutoImportProvider: () => this.importableProgram(),
      getGlobalTypingsCacheLocation: () => undefined,
    });
    return this.exportMap;
  }

  /** Editing a file only drops that file's exports; adding files drops all. */
  refreshExports() {
    const map = this.exportMap;
    const before = this.exportMapProgram;
    const after = this.program();
    this.exportMapProgram = after;
    if (!map || before === after || map.isEmpty()) return;
    map.releaseSymbols();
    const same = before && after && before.getSourceFiles().length === after.getSourceFiles().length;
    if (!same) return map.clear();
    for (const path of this.engine.open.paths()) {
      const old = before.getSourceFile(path);
      const next = after.getSourceFile(path);
      if (old === next) continue;
      if (!old || !next) return map.clear();
      map.onFileChanged(old, next, false);
    }
  }

  private building = false;

  private importableProgram(): TS.Program | undefined {
    if (this.building) return undefined;
    if (!this.importable) {
      this.building = true;
      try {
        const files = this.importableFiles();
        const { ts, registry } = this.engine;
        const options = { ...this.options, noLib: true, types: [], skipLibCheck: true, allowJs: false, checkJs: false, noResolve: false };
        this.importable = { files, service: ts.createLanguageService(this.host(() => files, () => options, false), registry) };
      } finally {
        this.building = false;
      }
    }
    return this.importable.files.length ? this.importable.service.getProgram() : undefined;
  }

  /** Type entry points of every package in package.json, `exports` subpaths included. */
  private importableFiles(): string[] {
    const { ts, disk } = this.engine;
    const names = new Set<string>();
    for (let dir = this.dir, level = 0; level < 12; level++) {
      const text = disk.readFile(`${dir === "/" ? "" : dir}/package.json`);
      if (text) {
        try {
          const json = JSON.parse(text) as Record<string, Record<string, string> | undefined>;
          for (const field of ["dependencies", "devDependencies", "peerDependencies"]) for (const name of Object.keys(json[field] ?? {})) names.add(name);
        } catch {
          // Half-edited package.json: skip it until it parses again.
        }
        // Only this package's own dependencies, plus the workspace root's.
        if ([...names].length > MAX_IMPORTABLE_PACKAGES) break;
      }
      const parent = dirname(dir);
      if (parent === dir) break;
      dir = parent;
    }
    const host = this.host(() => [], () => this.options, false) as unknown as TS.ModuleResolutionHost;
    const compiler = ts as Compiler;
    const state = compiler.getTemporaryModuleResolutionState(undefined, host, this.options);
    const files = new Set<string>();
    for (const name of [...names].filter((n) => !n.startsWith("@types/")).slice(0, MAX_IMPORTABLE_PACKAGES)) {
      const typesName = `@types/${name.startsWith("@") ? name.slice(1).replace("/", "__") : name}`;
      for (const candidate of [name, typesName]) {
        const dir = this.findPackage(candidate);
        if (!dir) continue;
        let found: string[] | false | undefined;
        try {
          const info = compiler.getPackageJsonInfo(dir, false, state);
          found = info ? compiler.getEntrypointsFromPackageJsonInfo(info, this.options, host, undefined) : undefined;
        } catch {
          continue;
        }
        const typed = (found || []).filter((path) => /\.[cm]?tsx?$/.test(path)).map((path) => disk.realpath(path));
        for (const path of typed) if (files.size < MAX_IMPORTABLE_FILES) files.add(path);
        if (typed.length) break;
      }
    }
    const program = this.service?.getProgram();
    const list = [...files].filter((path) => !program?.getSourceFile(path));
    disk.prefetch(list);
    return list;
  }

  private findPackage(name: string): string | null {
    const { disk } = this.engine;
    for (let dir = this.dir; ; ) {
      const candidate = `${dir === "/" ? "" : dir}/node_modules/${name}`;
      if (disk.directoryExists(candidate)) return candidate;
      const parent = dirname(dir);
      if (parent === dir) return null;
      dir = parent;
    }
  }
}

export class Engine {
  readonly registry: TS.DocumentRegistry;
  private projects = new Map<string, Project>();
  private owners = new Map<string, Project>();

  constructor(
    readonly ts: typeof TS,
    readonly disk: Disk,
    readonly open: OpenFiles,
    readonly libs: Record<string, string>,
    /** Language of an open file, for names that don't tell (e.g. a .js with JSX). */
    readonly kindOf: (path: string) => TS.ScriptKind,
  ) {
    this.registry = ts.createDocumentRegistry(disk.caseSensitive);
  }

  readonly readDirectory = (path: string, extensions?: readonly string[], exclude?: readonly string[], include?: readonly string[], depth?: number) =>
    (this.ts as Compiler).matchFiles(
      path,
      extensions,
      exclude,
      include,
      this.disk.caseSensitive,
      path,
      depth,
      (dir) => this.disk.entries(dir),
      (dir) => this.disk.realpath(dir),
    );

  parse(config: string): TS.ParsedCommandLine {
    const read = (path: string) => this.open.get(path)?.getText() ?? this.disk.readFile(path);
    const { config: json } = this.ts.readConfigFile(config, read);
    return this.ts.parseJsonConfigFileContent(
      json ?? {},
      {
        useCaseSensitiveFileNames: this.disk.caseSensitive,
        readDirectory: this.readDirectory,
        fileExists: (path) => this.disk.fileExists(path),
        readFile: read,
      },
      dirname(config),
      undefined,
      config,
    );
  }

  private findConfig(path: string): string | null {
    for (let dir = dirname(path); ; ) {
      for (const name of ["tsconfig.json", "jsconfig.json"]) {
        const candidate = `${dir === "/" ? "" : dir}/${name}`;
        if (this.disk.fileExists(candidate)) return candidate;
      }
      const parent = dirname(dir);
      if (parent === dir) return null;
      dir = parent;
    }
  }

  private project(config: string | null, dir: string): Project {
    const key = config ?? `none:${dir}`;
    let project = this.projects.get(key);
    if (!project) {
      if (config) this.disk.loadTree(dir);
      project = new Project(this, config, dir);
      this.projects.set(key, project);
    }
    return project;
  }

  /** The project a file is checked in. */
  projectFor(path: string): Project {
    let project = this.owners.get(path);
    if (!project) {
      const config = this.findConfig(path);
      project = this.project(config, config ? dirname(config) : dirname(path));
      if (config && !project.owns(path)) project = this.referenced(config, path, new Set([config])) ?? project;
      if (!project.owns(path)) project.extra.add(path);
      this.owners.set(path, project);
    }
    project.sync();
    return project;
  }

  /** Solution-style configs (Vite, Nx) only point at the configs that own files. */
  private referenced(config: string, path: string, seen: Set<string>): Project | null {
    let fallback: Project | null = null;
    for (const reference of this.parse(config).projectReferences ?? []) {
      const target = this.ts.resolveProjectReferencePath(reference);
      if (seen.has(target) || !this.disk.fileExists(target)) continue;
      seen.add(target);
      const project = this.project(target, dirname(target));
      if (project.owns(path)) return project;
      const nested = this.referenced(target, path, seen);
      if (nested) return nested;
      if (path.startsWith(`${project.dir}/`) && this.project(config, dirname(config)).options.jsx === undefined && project.options.jsx !== undefined) fallback ??= project;
    }
    return fallback;
  }

  /** Something changed on disk; look again at whatever it affects. */
  changed(change: { paths: string[]; structure: boolean; packages: boolean; overflow: boolean }) {
    if (change.overflow) this.disk.refresh(() => true);
    else {
      if (change.packages) this.disk.refresh((path) => path.includes("/node_modules/"));
      this.disk.forget(change.paths);
    }
    const names = change.paths.map(basename);
    const configs = change.overflow || names.some((name) => /^(ts|js)config.*\.json$/.test(name) || name === "package.json");
    const structure = change.structure && change.paths.some((path) => SCRIPT.test(path) || !basename(path).includes("."));
    if (!configs && !structure && !change.packages && !change.overflow) return;
    this.owners.clear();
    for (const project of this.projects.values()) {
      project.extra.clear();
      project.reload();
      if (configs || change.packages || change.overflow) project.dropImportable();
    }
  }

  /** Load a bit more of the projects in use. False when there's nothing left. */
  loadMore(): boolean {
    for (const project of new Set(this.owners.values())) {
      if (!project.loadMore()) continue;
      project.program();
      return true;
    }
    return false;
  }

  dispose() {
    for (const project of this.projects.values()) project.dispose();
    this.projects.clear();
    this.owners.clear();
  }
}

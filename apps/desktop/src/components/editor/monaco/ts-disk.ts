// The TypeScript worker's view of the disk: a cache over synchronous reads.
// TypeScript asks thousands of small questions ("is there an index.d.ts in
// this folder?"), so folders are listed once and answered from memory until a
// change on disk clears them.

/** Names in a folder; `links` are the ones that point somewhere else. */
export type Listing = { files: string[]; dirs: string[]; links: string[] };

/** Raw access. The app reads through Rust (./ts-disk-app.ts); tests use Node. */
export type DiskSource = {
  read(path: string): string | undefined;
  list(path: string): Listing | undefined;
  realpath(path: string): string | undefined;
  /** Every project folder under `path` at once (dependencies not entered). */
  tree(path: string): Record<string, Listing>;
  bulk(paths: string[]): Array<string | null>;
};

type Dir = { files: Map<string, string>; dirs: Map<string, string>; links: Set<string> };
type Text = { text: string; version: number };

export function dirname(path: string): string {
  const index = path.lastIndexOf("/");
  if (index < 0) return ".";
  if (index === 0) return "/";
  return /^[A-Za-z]:$/.test(path.slice(0, index)) ? path.slice(0, index + 1) : path.slice(0, index);
}

export function basename(path: string): string {
  return path.slice(path.lastIndexOf("/") + 1);
}

const BULK = 300;
const PACKAGE_ROOT = /\/node_modules\/(?:@[^/]+\/)?[^/@.][^/]*$/;
const DECLARATION = /\.d\.[cm]?ts$/i;
/** Declaration files next to the one being read are usually wanted next. */
const MAX_NEIGHBOURS = 160;

export class Disk {
  private dirs = new Map<string, Dir | null>();
  private texts = new Map<string, Text | null>();
  private real = new Map<string, string>();
  private versions = 0;

  constructor(
    private readonly source: DiskSource,
    /** macOS and Windows disks treat `Button.tsx` and `button.tsx` as one file. */
    readonly caseSensitive: boolean,
  ) {}

  private key(name: string) {
    return this.caseSensitive ? name : name.toLowerCase();
  }

  private clean(path: string) {
    return path.length > 1 && path.endsWith("/") && !/^[A-Za-z]:\/$/.test(path) ? path.slice(0, -1) : path;
  }

  private toDir(listing: Listing): Dir {
    return {
      files: new Map(listing.files.map((name) => [this.key(name), name])),
      dirs: new Map(listing.dirs.map((name) => [this.key(name), name])),
      links: new Set(listing.links.map((name) => this.key(name))),
    };
  }

  private dir(path: string): Dir | null {
    const at = this.key(path);
    const known = this.dirs.get(at);
    if (known !== undefined) return known;
    // A folder whose parent doesn't list it isn't there; no need to ask.
    const parent = dirname(path);
    if (parent !== path) {
      const above = this.dirs.get(this.key(parent));
      if (above === null || (above && !above.dirs.has(this.key(basename(path))))) {
        this.dirs.set(at, null);
        return null;
      }
    }
    // A package is about to be explored: learn all its folders at once.
    if (PACKAGE_ROOT.test(path)) {
      this.loadTree(path);
      const loaded = this.dirs.get(at);
      if (loaded) return loaded;
    }
    const listing = this.source.list(path);
    const dir = listing ? this.toDir(listing) : null;
    this.dirs.set(at, dir);
    return dir;
  }

  fileExists(path: string): boolean {
    return this.dir(dirname(path))?.files.has(this.key(basename(path))) ?? false;
  }

  directoryExists(path: string): boolean {
    return this.dir(this.clean(path)) !== null;
  }

  getDirectories(path: string): string[] {
    return [...(this.dir(this.clean(path))?.dirs.values() ?? [])];
  }

  entries(path: string): { files: string[]; directories: string[] } {
    const dir = this.dir(this.clean(path || "/"));
    return { files: [...(dir?.files.values() ?? [])].sort(), directories: [...(dir?.dirs.values() ?? [])].sort() };
  }

  private text(path: string): Text | null {
    const at = this.key(path);
    const known = this.texts.get(at);
    if (known !== undefined) return known;
    if (path.includes("/node_modules/") && DECLARATION.test(path)) {
      const folder = dirname(path);
      const neighbours = [...(this.dir(folder)?.files.values() ?? [])].filter((name) => DECLARATION.test(name));
      if (neighbours.length > 1 && neighbours.length <= MAX_NEIGHBOURS) {
        this.prefetch(neighbours.map((name) => `${folder}/${name}`));
        const loaded = this.texts.get(at);
        if (loaded) return loaded;
      }
    }
    const text = this.fileExists(path) ? this.source.read(path) : undefined;
    const entry = text === undefined ? null : { text, version: ++this.versions };
    this.texts.set(at, entry);
    return entry;
  }

  readFile(path: string): string | undefined {
    return this.text(path)?.text;
  }

  version(path: string): string {
    return String(this.text(path)?.version ?? 0);
  }

  realpath(path: string): string {
    const known = this.real.get(path);
    if (known !== undefined) return known;
    // Inside a folder already seen, only links lead elsewhere.
    const parent = dirname(path);
    const above = parent === path ? null : this.dirs.get(this.key(parent));
    const name = basename(path);
    const plain = above && !above.links.has(this.key(name)) && (above.files.has(this.key(name)) || above.dirs.has(this.key(name)));
    const real = plain ? `${this.realpath(parent).replace(/\/$/, "")}/${above.files.get(this.key(name)) ?? above.dirs.get(this.key(name)) ?? name}` : (this.source.realpath(path) ?? path);
    this.real.set(path, real);
    return real;
  }

  /** Learn a whole project's folders in one request. */
  loadTree(root: string) {
    for (const [path, listing] of Object.entries(this.source.tree(this.clean(root)))) this.dirs.set(this.key(path), this.toDir(listing));
  }

  /** Read many files in a few requests instead of one each. */
  prefetch(paths: readonly string[]) {
    this.fetch(paths.filter((path) => !this.texts.has(this.key(path))));
  }

  private fetch(paths: string[]) {
    for (let i = 0; i < paths.length; i += BULK) {
      const chunk = paths.slice(i, i + BULK);
      const texts = this.source.bulk(chunk);
      chunk.forEach((path, n) => {
        const text = texts[n];
        // Left out (too large for one batch): read on its own when needed.
        if (typeof text !== "string") return;
        const at = this.key(path);
        const old = this.texts.get(at);
        // Unchanged text keeps its version, so it isn't parsed again.
        if (old?.text !== text) this.texts.set(at, { text, version: ++this.versions });
      });
    }
  }

  /** These files or folders changed on disk. */
  forget(paths: readonly string[]) {
    for (const path of paths) {
      const at = this.key(path);
      this.texts.delete(at);
      this.real.delete(path);
      this.dirs.delete(this.key(dirname(path)));
      for (const dir of [...this.dirs.keys()]) if (dir === at || dir.startsWith(`${at}/`)) this.dirs.delete(dir);
      for (const file of [...this.texts.keys()]) if (file.startsWith(`${at}/`)) this.texts.delete(file);
    }
  }

  /**
   * Re-read what matches (all of node_modules after an install, or everything
   * after a big change). Files that turn out the same keep their version.
   */
  refresh(matches: (path: string) => boolean) {
    this.dirs.clear();
    this.real.clear();
    const known: string[] = [];
    for (const [path, entry] of [...this.texts]) {
      if (!matches(path)) continue;
      if (entry) known.push(path);
      else this.texts.delete(path);
    }
    const before = new Map(known.map((path) => [path, this.texts.get(path)]));
    this.fetch(known);
    // Not returned: gone (or too large for a batch), so look again when asked.
    for (const path of known) if (this.texts.get(path) === before.get(path) && !this.fileExists(path)) this.texts.delete(path);
  }
}

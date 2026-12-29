// The Files tab of the right panel: the project as a tree. A click looks at a
// file in the main area, a double click keeps its tab. Rows drag onto the
// message box or a terminal to hand the file to an agent.

import { invoke } from "@tauri-apps/api/core";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { ChevronRight, ChevronsDownUp, Ellipsis, FilePlus, Folder, FolderOpen, FolderPlus, Loader2, Search, X } from "lucide-react";
import { type ReactNode, useCallback, useEffect, useRef, useState } from "react";
import { FileIcon } from "@/components/editor/file-icon";
import { ContextMenu, ContextMenuContent, ContextMenuItem, ContextMenuSeparator, ContextMenuTrigger } from "@/components/ui/context-menu";
import { confirm } from "@/lib/confirm";
import { FILE_DRAG_TYPE, openDiff, runInTerminal } from "@/lib/kode-panel";
import { freeName, intoFolder } from "@/lib/file-names";
import { close, filesUnder, getPanes, renameFiles, updatePanes } from "@/lib/kode-panes";
import { useProjectFiles } from "@/lib/project-files";
import { onProjectChanged } from "@/lib/project-watch";
import { forgetDraft } from "@/lib/unsaved-drafts";
import { isUnsaved } from "@/lib/unsaved-files";
import { cn } from "@/lib/utils";
import { errorText, type FileEntry, GIT_MARK, type GitFileChange, type GitStatus, listDir } from "./panel-api";
import { isMac, showInFolder, theTrash } from "@/lib/platform";

const HIDDEN = new Set([".git", ".DS_Store"]);
const MATCHES = 200;
const iconButton = "grid size-7 shrink-0 place-items-center rounded-lg text-faint transition-colors row-hover hover:text-foreground";

const parentOf = (path: string) => (path.includes("/") ? path.slice(0, path.lastIndexOf("/")) : "");
const nameOf = (path: string) => path.slice(path.lastIndexOf("/") + 1);

/** Cut or copied in a tree, to paste in one of the same project. */
let picked: { root: string; path: string; cut: boolean } | null = null;

const quoted = (path: string) => (isMac ? `'${path.replaceAll("'", "'\\''")}'` : `"${path}"`);

export type OpenFile = (path: string, how?: "keep" | "beside") => void;

export function FileTree({ projectPath, active, status, current, onOpen, onAttach }: { projectPath: string; active: boolean; status: GitStatus | null; /** The file in front in the main area. */ current: string | null; onOpen: OpenFile; /** Hand it to the thread in front. */ onAttach: (path: string, isDir: boolean) => void }) {
  const [children, setChildren] = useState<Record<string, FileEntry[]>>({});
  const [expanded, setExpanded] = useState<Set<string>>(new Set());
  const [loading, setLoading] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [filter, setFilter] = useState("");
  const [editing, setEditing] = useState<{ kind: "rename"; path: string; isDir: boolean } | { kind: "create"; dir: string; isDir: boolean } | null>(null);
  // The field takes focus itself; a menu closing must not take it back.
  const editingRef = useRef(editing);
  editingRef.current = editing;
  // New files go next to what you last clicked.
  const [currentDir, setCurrentDir] = useState("");
  const tree = useRef<HTMLDivElement>(null);
  const [tracked, setTracked] = useState(projectPath);
  if (tracked !== projectPath) {
    setTracked(projectPath);
    setChildren({});
    setExpanded(new Set());
    setCurrentDir("");
    setEditing(null);
    setFilter("");
    setError(null);
  }

  const load = useCallback(
    async (dir: string, quiet = false) => {
      if (!quiet) setLoading(dir);
      try {
        const entries = await listDir(projectPath, dir);
        setChildren((now) => ({ ...now, [dir]: entries.filter((entry) => !HIDDEN.has(entry.name)) }));
        setError(null);
      } catch (caught) {
        if (!quiet) setError(errorText(caught));
        // The folder is gone; its parent's listing drops it.
        else if (dir) setChildren(({ [dir]: _gone, ...rest }) => rest);
      } finally {
        if (!quiet) setLoading(null);
      }
    },
    [projectPath],
  );

  const loaded = useRef(children);
  loaded.current = children;
  useEffect(() => {
    if (active && !children[""]) void load("");
  }, [active, children, load]);

  // Whatever an agent, an install or git adds, removes or renames shows up by itself.
  useEffect(
    () =>
      onProjectChanged((change) => {
        if (change.root !== projectPath || !(change.structure || change.overflow)) return;
        const touched = new Set(change.paths.map(parentOf));
        for (const dir of Object.keys(loaded.current)) if (change.overflow || touched.has(dir) || change.paths.includes(dir)) void load(dir, true);
      }),
    [projectPath, load],
  );

  const expand = useCallback(
    (dirs: string[]) => {
      for (const dir of dirs) if (!loaded.current[dir]) void load(dir, true);
      setExpanded((now) => (dirs.every((dir) => now.has(dir)) ? now : new Set([...now, ...dirs])));
    },
    [load],
  );

  // The tree follows the file you are looking at.
  useEffect(() => {
    if (!active || !current) return;
    const parts = current.split("/").slice(0, -1);
    expand(parts.map((_, index) => parts.slice(0, index + 1).join("/")));
    setCurrentDir(parts.join("/"));
  }, [active, current, expand]);
  const revealed = useRef<string | null>(null);
  useEffect(() => {
    if (!active || !current || revealed.current === current || !children[parentOf(current)]) return;
    revealed.current = current;
    tree.current?.querySelector(`[data-path="${CSS.escape(current)}"]`)?.scrollIntoView({ block: "nearest" });
  }, [active, current, children]);

  const toggle = (dir: string) => {
    setCurrentDir(dir);
    if (!expanded.has(dir)) return expand([dir]);
    setExpanded((now) => new Set([...now].filter((item) => item !== dir)));
  };

  const commitName = async (typed: string) => {
    // Enter also blurs the field as it goes away; only the first counts.
    const target = editingRef.current;
    editingRef.current = null;
    setEditing(null);
    const name = typed.trim();
    if (!target || !name) return;
    if (name.includes("..") || name.startsWith("/")) return setError("Use a plain name, or a path inside the folder.");
    try {
      if (target.kind === "create") {
        const path = target.dir ? `${target.dir}/${name}` : name;
        await invoke("kode_create_entry", { root: projectPath, path, isDir: target.isDir });
        await load(target.dir, true);
        if (target.isDir) expand([path]);
        else onOpen(path, "keep");
      } else {
        const dir = parentOf(target.path);
        const next = dir ? `${dir}/${name}` : name;
        if (next === target.path) return;
        if (filesUnder(getPanes(), projectPath, target.path).some(isUnsaved)) return setError("Save your changes before renaming.");
        await invoke("kode_rename_path", { root: projectPath, from: target.path, to: next });
        updatePanes((now) => renameFiles(now, projectPath, target.path, next));
        await load(dir, true);
        if (parentOf(next) !== dir) await load(parentOf(next), true);
      }
      setError(null);
    } catch (caught) {
      setError(errorText(caught));
    }
  };

  const trash = async (path: string, isDir: boolean) => {
    const open = filesUnder(getPanes(), projectPath, path);
    const body = open.some(isUnsaved) ? "Your unsaved changes are lost." : isDir ? "Everything in this folder goes with it." : undefined;
    if (!(await confirm({ title: `Move ${nameOf(path)} to the Trash?`, body, action: "Move to Trash", danger: true }))) return;
    try {
      await invoke("kode_trash_path", { root: projectPath, path });
      for (const tab of open) {
        const info = getPanes().tabs[tab];
        if (info?.kind === "file") forgetDraft(info.root, info.path);
      }
      updatePanes((now) => filesUnder(now, projectPath, path).reduce((next, tab) => close(next, tab, false), now));
      await load(parentOf(path), true);
      setError(null);
    } catch (caught) {
      setError(errorText(caught));
    }
  };

  const create = (dir: string, isDir: boolean) => {
    setFilter("");
    if (dir) expand([dir]);
    setEditing({ kind: "create", dir, isDir });
  };

  /* ---- Rows ---- */

  const changes = new Map<string, GitFileChange["status"]>(status?.files.map((file) => [file.path, file.status]));
  const changedDirs = new Set(status?.files.flatMap(({ path }) => path.split("/").slice(0, -1).map((_, index, parts) => parts.slice(0, index + 1).join("/"))));

  // The menu holds on to focus until it has closed, so what needs a field
  // (rename, new file) starts after that.
  const afterMenu = useRef<(() => void) | null>(null);
  const later = (run: () => void) => () => {
    afterMenu.current = run;
  };
  const onMenuClosed = (event: Event) => {
    const run = afterMenu.current;
    afterMenu.current = null;
    if (!run && !editingRef.current) return;
    event.preventDefault();
    run?.();
  };

  const attempt = async (work: () => Promise<unknown>) => {
    try {
      await work();
      setError(null);
    } catch (caught) {
      setError(errorText(caught));
    }
  };
  const namesIn = async (dir: string) => (await listDir(projectPath, dir)).map((entry) => entry.name);
  const duplicate = (path: string) =>
    attempt(async () => {
      const dir = parentOf(path);
      const to = intoFolder(dir, freeName(nameOf(path), await namesIn(dir)));
      await invoke("kode_copy_path", { root: projectPath, from: path, to });
      await load(dir, true);
    });
  const pick = (path: string, cut: boolean) => {
    picked = { root: projectPath, path, cut };
  };
  const paste = (dir: string) =>
    attempt(async () => {
      if (!picked || picked.root !== projectPath) return;
      const { path: from, cut } = picked;
      if (cut && parentOf(from) === dir) return;
      if (dir === from || dir.startsWith(`${from}/`)) throw new Error("A folder can't go inside itself.");
      const to = intoFolder(dir, freeName(nameOf(from), await namesIn(dir)));
      if (cut) {
        if (filesUnder(getPanes(), projectPath, from).some(isUnsaved)) throw new Error("Save your changes before moving.");
        await invoke("kode_rename_path", { root: projectPath, from, to });
        updatePanes((now) => renameFiles(now, projectPath, from, to));
        picked = null;
        await load(parentOf(from), true);
      } else await invoke("kode_copy_path", { root: projectPath, from, to });
      if (dir) expand([dir]);
      await load(dir, true);
    });
  const canPaste = () => picked?.root === projectPath;
  const terminalIn = (dir: string) => runInTerminal({ name: dir ? nameOf(dir) : "Terminal", command: `cd ${quoted(dir ? `${projectPath}/${dir}` : projectPath)}` });

  const nameField = (depth: number, isDir: boolean, initial: string) => (
    <NameField
      depth={depth}
      isDir={isDir}
      initial={initial}
      onCommit={(name) => void commitName(name)}
      onCancel={() => {
        editingRef.current = null;
        setEditing(null);
      }}
    />
  );

  const row = (path: string, isDir: boolean, depth: number, found = false): ReactNode => {
    const open = expanded.has(path);
    const mark = changes.get(path);
    const Icon = open ? FolderOpen : Folder;
    return (
      <ContextMenu key={path}>
        <ContextMenuTrigger asChild>
          <div className="group/row relative">
          <button
            type="button"
            data-path={path}
            data-dir={isDir || undefined}
            aria-expanded={isDir ? open : undefined}
            title={found ? path : undefined}
            draggable
            onDragStart={(event) => {
              event.dataTransfer.setData(FILE_DRAG_TYPE, JSON.stringify({ path, isDir }));
              event.dataTransfer.setData("text/plain", path);
              event.dataTransfer.effectAllowed = "copy";
            }}
            onClick={() => (isDir ? toggle(path) : onOpen(path))}
            onDoubleClick={() => !isDir && onOpen(path, "keep")}
            style={{ paddingLeft: 8 + depth * 12 }}
            className={cn(
              "flex h-7 w-full items-center gap-1.5 rounded-lg pr-2 text-left text-label transition-colors outline-none focus-visible:ring-1 focus-visible:ring-ring",
              path === current ? "bg-selected text-foreground" : "text-muted-foreground row-hover hover:text-foreground",
            )}
          >
            {isDir ? <ChevronRight size={12} strokeWidth={1.8} className={cn("shrink-0 text-faint transition-transform", open && "rotate-90")} /> : found ? null : <span className="w-3 shrink-0" />}
            {isDir ? <Icon size={13} strokeWidth={1.6} className="shrink-0 text-faint" /> : <FileIcon path={path} className="shrink-0 text-faint" />}
            <span className={cn("truncate", mark && GIT_MARK[mark].tone)}>{nameOf(path)}</span>
            {found ? <span className="min-w-0 flex-1 truncate text-faint">{parentOf(path)}</span> : null}
            {loading === path ? <Loader2 size={11} className="ml-auto shrink-0 animate-spin text-faint" /> : mark ? <span className={cn("ml-auto shrink-0 text-caption", GIT_MARK[mark].tone)}>{GIT_MARK[mark].letter}</span> : isDir && !open && changedDirs.has(path) ? <span className="mr-0.5 ml-auto size-1.5 shrink-0 rounded-full bg-caution/70" /> : null}
          </button>
          <button
            type="button"
            tabIndex={-1}
            title="More"
            aria-label={`More for ${nameOf(path)}`}
            onClick={(event) => {
              // The same menu a right click opens.
              const box = event.currentTarget.getBoundingClientRect();
              event.currentTarget.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: box.left, clientY: box.bottom }));
            }}
            className="absolute inset-y-0.5 right-1 grid w-6 place-items-center rounded-md bg-raised text-muted-foreground opacity-0 group-hover/row:opacity-100 hover:text-foreground"
          >
            <Ellipsis size={13} strokeWidth={1.7} />
          </button>
          </div>
        </ContextMenuTrigger>
        <ContextMenuContent onCloseAutoFocus={onMenuClosed}>
          {isDir ? null : (
            <>
              <ContextMenuItem onSelect={() => onOpen(path, "keep")}>Open</ContextMenuItem>
              <ContextMenuItem onSelect={() => onOpen(path, "beside")}>Open to the side</ContextMenuItem>
              <ContextMenuItem onSelect={() => void attempt(() => invoke("kode_open_path", { root: projectPath, path }))}>Open in its default app</ContextMenuItem>
              {mark ? <ContextMenuItem onSelect={() => openDiff(path)}>See changes</ContextMenuItem> : null}
              <ContextMenuSeparator />
            </>
          )}
          <ContextMenuItem onSelect={later(() => create(isDir ? path : parentOf(path), false))}>New file…</ContextMenuItem>
          <ContextMenuItem onSelect={later(() => create(isDir ? path : parentOf(path), true))}>New folder…</ContextMenuItem>
          <ContextMenuSeparator />
          <ContextMenuItem onSelect={() => onAttach(path, isDir)}>Add to chat</ContextMenuItem>
          <ContextMenuItem onSelect={() => terminalIn(isDir ? path : parentOf(path))}>Open in terminal</ContextMenuItem>
          <ContextMenuItem onSelect={() => void revealItemInDir(`${projectPath}/${path}`).catch((caught) => setError(errorText(caught)))}>{showInFolder}</ContextMenuItem>
          <ContextMenuSeparator />
          <ContextMenuItem onSelect={() => pick(path, true)}>Cut</ContextMenuItem>
          <ContextMenuItem onSelect={() => pick(path, false)}>Copy</ContextMenuItem>
          <ContextMenuItem disabled={!canPaste()} onSelect={() => void paste(isDir ? path : parentOf(path))}>
            Paste
          </ContextMenuItem>
          <ContextMenuItem onSelect={() => void duplicate(path)}>Duplicate</ContextMenuItem>
          <ContextMenuSeparator />
          <ContextMenuItem onSelect={() => void navigator.clipboard.writeText(`${projectPath}/${path}`)}>Copy path</ContextMenuItem>
          <ContextMenuItem onSelect={() => void navigator.clipboard.writeText(path)}>Copy relative path</ContextMenuItem>
          <ContextMenuSeparator />
          <ContextMenuItem onSelect={later(() => setEditing({ kind: "rename", path, isDir }))}>Rename…</ContextMenuItem>
          <ContextMenuItem onSelect={() => void trash(path, isDir)} className="text-danger">
            Move to {theTrash.replace("the ", "")}
          </ContextMenuItem>
        </ContextMenuContent>
      </ContextMenu>
    );
  };

  const rowsOf = (dir: string, depth: number): ReactNode => (
    <>
      {editing?.kind === "create" && editing.dir === dir ? nameField(depth, editing.isDir, "") : null}
      {(children[dir] ?? []).map((entry) => (
        <div key={entry.path}>
          {editing?.kind === "rename" && editing.path === entry.path ? nameField(depth, entry.is_dir, entry.name) : row(entry.path, entry.is_dir, depth)}
          {entry.is_dir && expanded.has(entry.path) ? rowsOf(entry.path, depth + 1) : null}
        </div>
      ))}
    </>
  );

  // Arrows move and fold like in an editor; F2 renames, ⌘⌫ trashes.
  const onKeyDown = (event: React.KeyboardEvent) => {
    const at = (event.target as HTMLElement).closest<HTMLElement>("[data-path]");
    const path = at?.dataset.path;
    if (!at || !path) return;
    const isDir = at.dataset.dir !== undefined;
    const all = [...(tree.current?.querySelectorAll<HTMLElement>("[data-path]") ?? [])];
    const focus = (to: HTMLElement | null | undefined) => to?.focus();
    if (event.key === "ArrowDown") focus(all[all.indexOf(at) + 1]);
    else if (event.key === "ArrowUp") focus(all[all.indexOf(at) - 1]);
    else if (event.key === "ArrowRight" && isDir) expanded.has(path) ? focus(all[all.indexOf(at) + 1]) : toggle(path);
    else if (event.key === "ArrowLeft") isDir && expanded.has(path) ? toggle(path) : focus(all.find((item) => item.dataset.path === parentOf(path)));
    else if (event.key === "F2") setEditing({ kind: "rename", path, isDir });
    else if (event.key === "Backspace" && (event.metaKey || event.ctrlKey)) void trash(path, isDir);
    else return;
    event.preventDefault();
  };

  const searching = filter.trim() !== "";
  const matches = useProjectFiles(projectPath, filter, { limit: MATCHES, wanted: active && searching });

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex h-10 shrink-0 items-center gap-0.5 border-b border-edge pr-1.5 pl-3">
        <Search size={13} strokeWidth={1.7} className="shrink-0 text-faint" />
        <input
          value={filter}
          onChange={(event) => setFilter(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Escape") setFilter("");
            else if (event.key === "Enter" && matches?.[0]) onOpen(matches[0], "keep");
            else if (event.key === "ArrowDown") tree.current?.querySelector<HTMLElement>("[data-path]")?.focus();
            else return;
            event.preventDefault();
          }}
          placeholder="Find a file"
          aria-label="Find a file"
          spellCheck={false}
          className="h-full min-w-0 flex-1 bg-transparent px-1.5 text-label outline-none placeholder:text-faint"
        />
        {searching ? (
          <button type="button" title="Clear" aria-label="Clear" onClick={() => setFilter("")} className={iconButton}>
            <X size={13} strokeWidth={1.7} />
          </button>
        ) : (
          <>
            <button type="button" title="New file" aria-label="New file" onClick={() => create(currentDir, false)} className={iconButton}>
              <FilePlus size={13} strokeWidth={1.6} />
            </button>
            <button type="button" title="New folder" aria-label="New folder" onClick={() => create(currentDir, true)} className={iconButton}>
              <FolderPlus size={13} strokeWidth={1.6} />
            </button>
            <button type="button" title="Collapse all" aria-label="Collapse all" onClick={() => setExpanded(new Set())} className={iconButton}>
              <ChevronsDownUp size={13} strokeWidth={1.6} />
            </button>
          </>
        )}
      </div>
      {error ? (
        <p role="alert" className="shrink-0 px-3 pt-2 text-label text-danger">
          {error}
        </p>
      ) : null}
      <ContextMenu>
        <ContextMenuTrigger asChild>
      <div ref={tree} onKeyDown={onKeyDown} className="min-h-0 flex-1 overflow-y-auto p-1.5 pb-6">
        {searching ? (
          matches === null ? null : matches.length ? (
            matches.map((path) => row(path, false, 0, true))
          ) : (
            <p className="px-2 py-1.5 text-label text-muted-foreground">No files match.</p>
          )
        ) : children[""] ? (
          rowsOf("", 0)
        ) : error ? null : (
          <Loader2 size={14} className="mx-auto mt-6 animate-spin text-faint" />
        )}
      </div>
        </ContextMenuTrigger>
        <ContextMenuContent onCloseAutoFocus={onMenuClosed}>
          <ContextMenuItem onSelect={later(() => create("", false))}>New file…</ContextMenuItem>
          <ContextMenuItem onSelect={later(() => create("", true))}>New folder…</ContextMenuItem>
          <ContextMenuItem disabled={!canPaste()} onSelect={() => void paste("")}>
            Paste
          </ContextMenuItem>
          <ContextMenuSeparator />
          <ContextMenuItem onSelect={() => terminalIn("")}>Open in terminal</ContextMenuItem>
          <ContextMenuItem onSelect={() => void revealItemInDir(projectPath).catch((caught) => setError(errorText(caught)))}>{showInFolder}</ContextMenuItem>
          <ContextMenuItem onSelect={() => void navigator.clipboard.writeText(projectPath)}>Copy project path</ContextMenuItem>
          <ContextMenuSeparator />
          <ContextMenuItem onSelect={() => Object.keys(loaded.current).forEach((dir) => void load(dir, true))}>Refresh</ContextMenuItem>
          <ContextMenuItem onSelect={() => setExpanded(new Set())}>Collapse all</ContextMenuItem>
        </ContextMenuContent>
      </ContextMenu>
    </div>
  );
}

function NameField({ depth, isDir, initial, onCommit, onCancel }: { depth: number; isDir: boolean; initial: string; onCommit: (name: string) => void; onCancel: () => void }) {
  const ref = useRef<HTMLInputElement>(null);
  // Whatever opened the field (a menu closing) may still move focus for a
  // moment; until then a blur isn't you leaving.
  const settled = useRef(false);
  useEffect(() => {
    const input = ref.current;
    if (!input) return;
    const dot = initial.lastIndexOf(".");
    input.focus();
    input.setSelectionRange(0, isDir || dot <= 0 ? initial.length : dot);
    input.scrollIntoView({ block: "nearest" });
    const timer = window.setTimeout(() => (settled.current = true), 250);
    return () => window.clearTimeout(timer);
  }, [initial, isDir]);
  const [name, setName] = useState(initial);
  return (
    <div style={{ paddingLeft: 8 + depth * 12 }} className="flex h-7 items-center gap-1.5 pr-1">
      <span className="w-3 shrink-0" />
      {isDir ? <Folder size={13} strokeWidth={1.6} className="shrink-0 text-faint" /> : <FileIcon path={name} className="shrink-0 text-faint" />}
      <input
        ref={ref}
        value={name}
        onChange={(event) => setName(event.target.value)}
        spellCheck={false}
        autoCapitalize="off"
        autoCorrect="off"
        onKeyDown={(event) => {
          event.stopPropagation();
          if (event.nativeEvent.isComposing) return;
          if (event.key === "Enter") onCommit(name);
          if (event.key === "Escape") onCancel();
        }}
        onBlur={() => {
          if (!settled.current) return void requestAnimationFrame(() => ref.current?.focus());
          // Switching to another app keeps the field open.
          if (document.hasFocus()) onCommit(name);
        }}
        aria-label={isDir ? "Folder name" : "File name"}
        className="h-6 min-w-0 flex-1 rounded-md border border-edge-strong bg-pane px-1.5 text-label outline-none focus:border-ring"
      />
    </div>
  );
}

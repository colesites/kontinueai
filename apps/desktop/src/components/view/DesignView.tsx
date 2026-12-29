// Design: an agent draws screens, you change them by chat or by hand, and the
// coding agent gets the exact result.

import { deviceStore } from "@/lib/device-store";
import { withoutWorktrees } from "@/lib/kode-worktree-home";
import { ArrowLeft, Frame as FrameIcon, Hammer, Hand, MoreHorizontal, MousePointer2, Plus, Redo2, Square, Trash2, Type, Undo2 } from "lucide-react";
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { Canvas, fitView, type Tool, type View } from "@/components/design/Canvas";
import { type ChatState, DesignComposer, DesignMessages } from "@/components/design/DesignChat";
import { isText, layerName } from "@/components/design/dom";
import { Inspector } from "@/components/design/Inspector";
import { Layers } from "@/components/design/Layers";
import { useDesignEditor } from "@/components/design/use-design-editor";
import { ProjectIcon } from "@/components/kode/Logo";
import { Page } from "@/components/layout/ViewHeader";
import { PillButton, Select } from "@/components/settings/settings-ui";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { getSettings } from "@/lib/app-settings";
import { composeThread } from "@/lib/kode-compose";
import { applyScreens, createDesign, DESIGN_SYSTEM, type Design, type DesignMessage, designPrompt, getDesign, handOff, parseReply, removeDesign, screenDocument, updateDesign, useDesigns } from "@/lib/kode-designs";
import { runOnce } from "@/lib/kode-run-once";
import { useKodeWorkspace } from "@/lib/kode-workspace";
import { confirm } from "@/lib/confirm";
import { cn } from "@/lib/utils";
import { KODE_MODEL_ID } from "@repo/ai/lib/kode";
import { keyText } from "@/lib/kode-keybindings";

const MODEL_KEY = "kontinue.design-model";
const IDLE: ChatState = { running: false, activity: "", error: null };

const confirmDelete = (name: string) => confirm({ title: `Delete ${name}?`, body: "Every screen in it goes too. This can't be undone.", action: "Delete", danger: true });

function useDesignModel() {
  const [modelId, setModelId] = useState(() => deviceStore.getItem(MODEL_KEY) ?? getSettings().defaultKodeModel ?? KODE_MODEL_ID);
  const choose = (id: string) => {
    deviceStore.setItem(MODEL_KEY, id);
    setModelId(id);
  };
  return [modelId, choose] as const;
}

const say = (role: DesignMessage["role"], text: string): DesignMessage => ({ id: crypto.randomUUID(), role, text, at: Date.now() });

/** The open design and a request it starts with, kept while the app runs so
 *  leaving the screen and coming back continues where it was. */
let openId: string | null = null;
let firstAsk: string | null = null;

export default function DesignView() {
  const designs = useDesigns();
  const [id, setId] = useState(openId);
  openId = id;
  const design = id ? designs.find((item) => item.id === id) : undefined;
  if (design) return <Editor key={design.id} design={design} onClose={() => setId(null)} />;
  return <Designs designs={designs} onOpen={setId} />;
}

// ---------------------------------------------------------------------------
// All designs
// ---------------------------------------------------------------------------

function Designs({ designs, onOpen }: { designs: Design[]; onOpen: (id: string) => void }) {
  const { folders } = useKodeWorkspace();
  const [modelId, setModelId] = useDesignModel();
  const [project, setProject] = useState(folders[0]?.path ?? "");
  const start = (text: string | null) => {
    const name = text ? text.replace(/\s+/g, " ").split(/[.!?\n]/)[0].slice(0, 48).trim() : "Untitled design";
    const design = createDesign(name || "Untitled design", project || null);
    firstAsk = text;
    onOpen(design.id);
  };
  return (
    <Page
      title="Design"
      count={designs.length || undefined}
      actions={
        <PillButton onClick={() => start(null)}>
          <Plus size={13} /> Blank canvas
        </PillButton>
      }
    >
      <div className="mx-auto w-full max-w-[1120px] px-6 pb-16">
        <div className="mx-auto max-w-[660px] pt-20 pb-14">
          <h2 className="mb-5 text-center text-2xl tracking-tight">What should it look like?</h2>
          <DesignComposer autoFocus modelId={modelId} onModel={setModelId} state={IDLE} onSend={start} onStop={() => {}} placeholder="Describe a screen, a flow, or a change to your app" />
          <div className="mt-2.5 flex items-center justify-center">
            <Select
              value={project}
              options={[...withoutWorktrees(folders).filter((folder) => folder.path).map((folder) => ({ value: folder.path, label: `Match ${folder.name}`, description: "Reads its styles and components" })), { value: "", label: "No project" }]}
              onChange={setProject}
            />
          </div>
        </div>
        <div className="grid grid-cols-2 gap-4 lg:grid-cols-3 xl:grid-cols-4">
          {designs.map((design) => (
            <DesignCard key={design.id} design={design} onOpen={() => onOpen(design.id)} />
          ))}
        </div>
      </div>
    </Page>
  );
}

function DesignCard({ design, onOpen }: { design: Design; onOpen: () => void }) {
  const first = design.screens[0];
  const scale = first ? Math.min(230 / first.width, 1) : 1;
  return (
    <div className="group/design relative overflow-hidden rounded-xl border border-edge transition-colors hover:border-edge-strong">
      <button type="button" onClick={onOpen} className="block w-full text-left">
        <span className="grid h-40 justify-center overflow-hidden bg-[#f1f1f1] pt-4 dark:bg-[#0a0a0a]">
          {first ? (
            <span className="block overflow-hidden rounded-t-md" style={{ width: first.width * scale, height: 160 }}>
              <iframe title={first.name} sandbox="" srcDoc={screenDocument(first)} tabIndex={-1} className="pointer-events-none border-0 bg-white" style={{ width: first.width, height: first.height, transform: `scale(${scale})`, transformOrigin: "0 0" }} />
            </span>
          ) : null}
        </span>
        <span className="flex items-center gap-2.5 border-t border-edge px-3 py-2.5">
          {design.projectPath ? <ProjectIcon path={design.projectPath} /> : null}
          <span className="min-w-0 flex-1">
            <span className="block truncate text-body font-medium">{design.name}</span>
            <span className="block text-label text-muted-foreground">
              {design.screens.length} {design.screens.length === 1 ? "screen" : "screens"}
            </span>
          </span>
        </span>
      </button>
      <button type="button" title="Delete" aria-label={`Delete ${design.name}`} onClick={async () => (await confirmDelete(design.name)) && removeDesign(design.id)} className="absolute right-2 bottom-3 grid size-7 place-items-center rounded-lg bg-pane text-muted-foreground opacity-0 transition-opacity group-hover/design:opacity-100 hover:text-danger focus-visible:opacity-100">
        <Trash2 size={13} />
      </button>
    </div>
  );
}

// ---------------------------------------------------------------------------
// One design
// ---------------------------------------------------------------------------

const TOOLS: { id: Tool; label: string; key: string; icon: typeof Square }[] = [
  { id: "select", label: "Select", key: "V", icon: MousePointer2 },
  { id: "hand", label: "Move around", key: "H", icon: Hand },
  { id: "screen", label: "Screen", key: "F", icon: FrameIcon },
  { id: "box", label: "Box", key: "R", icon: Square },
  { id: "text", label: "Text", key: "T", icon: Type },
];

// Requests keep going when you leave the screen.
const running = new Map<string, AbortController>();
const states = new Map<string, ChatState>();

function Editor({ design, onClose }: { design: Design; onClose: () => void }) {
  const editor = useDesignEditor(design);
  const { folders, newChat } = useKodeWorkspace();
  const [modelId, setModelId] = useDesignModel();
  const [tool, setTool] = useState<Tool>("select");
  const [view, setView] = useState<View>({ x: 0, y: 0, z: 0.75 });
  const [left, setLeft] = useState<"chat" | "layers">("chat");
  const [state, setStateNow] = useState<ChatState>(states.get(design.id) ?? IDLE);
  const [drawing, setDrawing] = useState<string | null>(null);
  const [building, setBuilding] = useState<string | null>(null);
  const area = useRef<HTMLDivElement>(null);
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const setState = (next: ChatState) => {
    states.set(design.id, next);
    if (mounted.current) setStateNow(next);
  };

  const project = folders.find((folder) => folder.path === design.projectPath);

  const rectOf = useCallback((id: string) => {
    const screen = getDesign(design.id)?.screens.find((item) => item.id === id);
    return screen ? { x: screen.x, y: screen.y, width: screen.width, height: editor.frames.current.get(id)?.height ?? screen.height } : null;
  }, [design.id, editor.frames]);

  const fit = useCallback(
    (ids?: string[]) => {
      const box = area.current?.getBoundingClientRect();
      const screens = getDesign(design.id)?.screens ?? [];
      const rects = (ids ?? screens.map((screen) => screen.id)).map(rectOf).filter((rect) => rect !== null);
      if (box) setView(fitView(rects, box.width, box.height));
    },
    [design.id, rectOf],
  );
  // biome-ignore lint/correctness/useExhaustiveDependencies: once, when it opens
  useLayoutEffect(() => fit(), []);

  const ask = async (text: string) => {
    if (running.has(design.id)) return;
    const now = getDesign(design.id) ?? design;
    const { element, screen } = editor;
    const selected = screen ? { screen: screen.name, html: element?.outerHTML ?? screen.html } : null;
    const prompt = designPrompt(now, text, selected);
    updateDesign(design.id, (current) => ({ messages: [...current.messages, say("user", text)] }));
    const controller = new AbortController();
    running.set(design.id, controller);
    setState({ running: true, activity: "Thinking", error: null });
    const before = now.screens;
    let seen = 0;
    let shown = 0;
    try {
      const reply = await runOnce({
        modelId,
        root: design.projectPath,
        system: DESIGN_SYSTEM,
        prompt,
        signal: controller.signal,
        onActivity: (activity) => setState({ running: true, activity, error: null }),
        onText: (partial) => {
          const drawn = parseReply(partial);
          setDrawing(drawn.drawing);
          if (drawn.drawing) setState({ running: true, activity: `Drawing ${drawn.drawing}…`, error: null });
          // Shown while it is drawn, a few times a second.
          if (drawn.screens.length && Date.now() - shown > 250) {
            shown = Date.now();
            const screens = applyScreens(before, drawn.screens);
            updateDesign(design.id, { screens: keepIds(getDesign(design.id)?.screens ?? [], screens) });
            if (drawn.screens.length !== seen) {
              seen = drawn.screens.length;
              window.setTimeout(() => fit(), 50);
            }
          }
        },
      });
      const { text: said, screens } = parseReply(reply);
      if (screens.length === 0 && !said) throw new Error("The agent sent nothing back. Try again, or pick another model.");
      // One undo step for the whole answer: back to before it, then forward.
      const drawnNow = getDesign(design.id)?.screens ?? before;
      const next = keepIds(drawnNow, applyScreens(before, screens));
      updateDesign(design.id, { screens: before });
      editor.setBase(before);
      editor.change(next);
      updateDesign(design.id, (current) => ({ messages: [...current.messages, say("assistant", said || "Done.")] }));
      setState(IDLE);
      window.setTimeout(() => fit(), 50);
    } catch (error) {
      updateDesign(design.id, { screens: before });
      const message = error instanceof Error ? error.message : String(error);
      setState({ running: false, activity: "", error: message === "Stopped." ? null : message });
    } finally {
      running.delete(design.id);
      if (mounted.current) setDrawing(null);
    }
  };

  // biome-ignore lint/correctness/useExhaustiveDependencies: the request typed on the list screen, once
  useEffect(() => {
    const text = firstAsk;
    firstAsk = null;
    if (text) void ask(text);
  }, []);

  const build = async () => {
    const root = design.projectPath;
    if (!root || !project) return;
    setBuilding("Saving");
    try {
      const prompt = await handOff(getDesign(design.id) ?? design, root);
      newChat(project.id);
      composeThread(prompt);
    } catch (error) {
      setBuilding(error instanceof Error ? error.message : String(error));
      return;
    }
    setBuilding(null);
  };

  const keys = useRef<(event: KeyboardEvent) => void>(() => {});
  keys.current = (event) => {
    const target = event.target as HTMLElement | null;
    if (target?.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(target?.tagName ?? "")) return;
    if (document.querySelector("[role=dialog], [data-radix-popper-content-wrapper]")) return;
    const mod = event.metaKey || event.ctrlKey;
    const key = event.key.toLowerCase();
    const done = () => {
      event.preventDefault();
      event.stopPropagation();
    };
    if (mod && key === "z") {
      done();
      return event.shiftKey ? editor.redo() : editor.undo();
    }
    if (mod && key === "d") return done(), editor.duplicate();
    if (mod && key === "c") return editor.copy() ? done() : undefined;
    if (mod && key === "x") return editor.copy() ? (done(), editor.remove()) : undefined;
    if (mod && key === "v") return done(), editor.paste();
    if (mod || event.altKey) return;
    if (event.key === "Backspace" || event.key === "Delete") return done(), editor.remove();
    if (event.key === "Escape") return done(), tool !== "select" ? setTool("select") : editor.parent();
    if (event.key === "Enter") return done(), event.shiftKey ? editor.parent() : editor.child();
    if (event.key.startsWith("Arrow")) {
      done();
      const by = event.shiftKey ? 10 : 1;
      const [dx, dy] = { ArrowLeft: [-by, 0], ArrowRight: [by, 0], ArrowUp: [0, -by], ArrowDown: [0, by] }[event.key] ?? [0, 0];
      return editor.nudge(dx, dy);
    }
    if (event.shiftKey && event.code === "Digit1") return done(), fit();
    if (event.shiftKey && event.code === "Digit2" && editor.screen) return done(), fit([editor.screen.id]);
    if (event.key === "+" || event.key === "=" || event.key === "-") return done(), zoom(event.key === "-" ? 1 / 1.25 : 1.25);
    const picked = TOOLS.find((item) => item.key.toLowerCase() === key);
    if (picked && !event.shiftKey) return done(), setTool(picked.id);
  };
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => keys.current(event);
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);

  const zoom = (factor: number) => {
    const box = area.current?.getBoundingClientRect();
    if (!box) return;
    setView((from) => {
      const z = Math.max(0.05, Math.min(8, from.z * factor));
      return { z, x: box.width / 2 - ((box.width / 2 - from.x) / from.z) * z, y: box.height / 2 - ((box.height / 2 - from.y) / from.z) * z };
    });
  };

  const icon = "grid size-7 place-items-center rounded-lg text-muted-foreground transition-colors row-hover hover:text-foreground disabled:opacity-35";
  const target = editor.element ? (isText(editor.element) ? `"${layerName(editor.element)}"` : layerName(editor.element)) : (editor.screen?.name ?? null);

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <header className="flex h-12 shrink-0 items-center gap-1.5 border-b border-edge px-3">
        <button type="button" title="All designs" aria-label="All designs" onClick={onClose} className={icon}>
          <ArrowLeft size={15} strokeWidth={1.7} />
        </button>
        <input value={design.name} aria-label="Design name" onChange={(event) => updateDesign(design.id, { name: event.target.value })} className="h-7 min-w-24 max-w-72 rounded-lg bg-transparent px-2 text-lead font-semibold text-ellipsis outline-none [field-sizing:content] hover:bg-hover focus:bg-hover" />
        <div className="min-w-2 flex-1" />
        <div role="toolbar" aria-label="Tools" className="flex items-center gap-0.5 rounded-xl border border-edge p-0.5">
          {TOOLS.map((item) => (
            <button key={item.id} type="button" aria-pressed={tool === item.id} title={`${item.label} (${item.key})`} aria-label={item.label} onClick={() => setTool(item.id)} className={cn(icon, tool === item.id && "bg-selected text-foreground")}>
              <item.icon size={14} strokeWidth={1.7} />
            </button>
          ))}
        </div>
        <button type="button" title={keyText("Undo (⌘Z)")} aria-label="Undo" disabled={!editor.canUndo} onClick={editor.undo} className={icon}>
          <Undo2 size={14} strokeWidth={1.7} />
        </button>
        <button type="button" title={keyText("Redo (⇧⌘Z)")} aria-label="Redo" disabled={!editor.canRedo} onClick={editor.redo} className={icon}>
          <Redo2 size={14} strokeWidth={1.7} />
        </button>
        <div className="min-w-2 flex-1" />
        <button type="button" title={keyText("Fit everything (⇧1)")} onClick={() => fit()} className="tnum h-7 rounded-lg px-2 text-label text-muted-foreground row-hover hover:text-foreground">
          {Math.round(view.z * 100)}%
        </button>
        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <button type="button" aria-label="More" title="More" className={icon}>
              <MoreHorizontal size={15} />
            </button>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end" className="w-60">
            {withoutWorktrees(folders).filter((folder) => folder.path).map((folder) => (
              <DropdownMenuItem key={folder.id} onSelect={() => updateDesign(design.id, { projectPath: folder.path })}>
                <ProjectIcon path={folder.path} />
                <span className="flex-1 truncate">For {folder.name}</span>
                {folder.path === design.projectPath ? <span className="text-faint">Current</span> : null}
              </DropdownMenuItem>
            ))}
            <DropdownMenuSeparator />
            <DropdownMenuItem disabled={!design.screens.length} onSelect={() => void navigator.clipboard.writeText(design.screens.map((screen) => screenDocument(screen)).join("\n"))}>
              Copy as HTML
            </DropdownMenuItem>
            <DropdownMenuItem
              className="text-danger"
              onSelect={async () => {
                if (!(await confirmDelete(design.name))) return;
                running.get(design.id)?.abort();
                removeDesign(design.id);
                onClose();
              }}
            >
              Delete design
            </DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>
        <PillButton tone="primary" disabled={!project || !design.screens.length || state.running} title={project ? `Saves the design in ${project.name} and starts a thread` : "Choose a project in the menu first"} onClick={() => void build()}>
          <Hammer size={13} /> {building ?? "Build with agent"}
        </PillButton>
      </header>

      <div className="flex min-h-0 flex-1">
        <aside aria-label={left === "chat" ? "Chat" : "Layers"} className="flex w-[280px] shrink-0 flex-col border-r border-edge bg-pane">
          <div role="tablist" className="flex h-10 shrink-0 items-center gap-4 border-b border-edge px-3.5 text-label">
            {(["chat", "layers"] as const).map((tab) => (
              <button key={tab} type="button" role="tab" aria-selected={left === tab} onClick={() => setLeft(tab)} className={cn("capitalize", left === tab ? "font-medium text-foreground" : "text-faint hover:text-foreground")}>
                {tab}
              </button>
            ))}
          </div>
          <div className="min-h-0 flex-1 overflow-y-auto">{left === "chat" ? <DesignMessages messages={design.messages} state={state} /> : <Layers editor={editor} />}</div>
          <div className="shrink-0 p-2.5">
            <DesignComposer
              modelId={modelId}
              onModel={setModelId}
              state={state}
              target={target}
              onClearTarget={() => editor.setSelection(null)}
              onSend={(text) => {
                setLeft("chat");
                void ask(text);
              }}
              onStop={() => running.get(design.id)?.abort()}
              placeholder={target ? "Change this" : design.screens.length ? "Ask for a change or another screen" : "Describe a screen"}
            />
          </div>
        </aside>
        <div ref={area} className="relative flex min-w-0 flex-1">
          <Canvas editor={editor} view={view} setView={setView} tool={tool} setTool={setTool} drawing={drawing} />
          {design.screens.length === 0 && !state.running ? (
            <p className="pointer-events-none absolute inset-0 grid place-items-center text-body text-muted-foreground">Describe a screen, or press F and draw one.</p>
          ) : null}
        </div>
        <Inspector editor={editor} />
      </div>
    </div>
  );
}

/** A screen drawn for the first time gets an id; keep it while it is redrawn. */
function keepIds(now: Design["screens"], next: Design["screens"]): Design["screens"] {
  return next.map((screen) => {
    const same = now.find((item) => item.name === screen.name);
    return same ? { ...screen, id: same.id } : screen;
  });
}

// The Kode screen: panes of tabs (lib/kode-panes.ts), the terminal along the
// bottom and the workspace panel on the right. It stays mounted while another
// screen is open, so shells, pages and running threads carry on.

import { memo, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { ViewErrorBoundary } from "@/components/layout/ViewErrorBoundary";
import { ViewHeader } from "@/components/layout/ViewHeader";
import PlanViewBase from "@/components/view/PlanView";
import { TextAnnotator } from "@/components/kode/TextAnnotator";
import { WorkspacePanel, type PanelTab } from "@/components/panel/WorkspacePanel";
import { setPanelResizing } from "@/components/panel/panel-api";
import { BrowserTab } from "@/components/panel/BrowserTab";
import { TerminalView } from "@/components/panel/TerminalTab";
import { useGitStatus } from "@/components/panel/use-git-status";
import { SnapshotDialog } from "@/components/kode/SnapshotDialog";
import { getSettings } from "@/lib/app-settings";
import { useKodeAgentRuntime } from "@/lib/kode-agent-runtime";
import { FileView } from "@/components/editor/FileView";
import { QuickOpen } from "@/components/editor/QuickOpen";
import { confirm } from "@/lib/confirm";
import { useKeybinding } from "@/lib/kode-keybindings";
import { forgetDraft } from "@/lib/unsaved-drafts";
import { isUnsaved } from "@/lib/unsaved-files";
import { focusFileTab } from "@/lib/editor-focus";
import { attachFile, onOpenDiff, onOpenPanel, onRunInTerminal, type TerminalRun } from "@/lib/kode-panel";
import {
  activate,
  adopt,
  close,
  type Divider,
  DRAFT,
  focusPane,
  getPanes,
  fileTab,
  keepTab,
  keepThread,
  showBeside,
  showFile,
  move,
  newTabId,
  openTab,
  type Panes,
  patchTab,
  place,
  type Rect,
  reopen,
  resizeSplit,
  show,
  showDraft,
  showThread,
  type SplitDirection,
  split,
  splitWith,
  type TabInfo,
  updatePanes,
  usePanes,
} from "@/lib/kode-panes";
import { useOpenAgent } from "@/lib/kode-open-agent";
import { KodePaneScope, useKodeWorkspace } from "@/lib/kode-workspace";
import { useProjectWatch } from "@/lib/project-watch";
import { cn } from "@/lib/utils";
import { BackgroundRuns } from "./kode/BackgroundRuns";
import { BottomTerminal } from "./kode/BottomTerminal";
import { DiffPane } from "./kode/DiffPane";
import { PaneDrop } from "./kode/PaneDrop";
import { type PaneActions, PaneTabs } from "./kode/PaneTabs";
import { isMac } from "@/lib/platform";

const PlanView = memo(PlanViewBase);

const STRIP = 40;
const PANEL_KEY = "kontinue.panel.open";
const TERMINAL_KEY = "kontinue.terminal.open";
const PROJECT_KEY = "kontinue.last-project";

const percent = (share: number) => `${share * 100}%`;
/** A pane's box, or the part of it under its tab strip. */
const boxOf = ({ x, y, w, h }: Rect, below = 0) => ({ left: percent(x), width: percent(w), top: `calc(${percent(y)} + ${below}px)`, height: `calc(${percent(h)} - ${below}px)` });

/** Remembered on this computer. */
function useFlag(key: string): [boolean, (open: boolean) => void] {
  const [on, setOn] = useState(() => localStorage.getItem(key) === "1");
  return [
    on,
    (open) => {
      setOn(open);
      localStorage.setItem(key, open ? "1" : "0");
    },
  ];
}

/** The line between two panes; drag it to share the space differently. */
function PaneDivider({ divider, stage }: { divider: Divider; stage: React.RefObject<HTMLDivElement | null> }) {
  const { id, dir, at, box } = divider;
  const row = dir === "row";
  const drag = (event: React.PointerEvent<HTMLHRElement>) => {
    const area = stage.current?.getBoundingClientRect();
    if (event.button !== 0 || !area) return;
    event.preventDefault();
    const grip = event.currentTarget;
    grip.setPointerCapture(event.pointerId);
    setPanelResizing(true);
    grip.onpointermove = (to) => {
      const share = row ? (to.clientX - area.left) / area.width : (to.clientY - area.top) / area.height;
      resizeSplit(id, row ? (share - box.x) / box.w : (share - box.y) / box.h);
    };
    grip.onpointerup = grip.onpointercancel = () => {
      grip.onpointermove = grip.onpointerup = grip.onpointercancel = null;
      setPanelResizing(false);
    };
  };
  return (
    <hr
      aria-label="Resize panes"
      aria-orientation={row ? "vertical" : "horizontal"}
      aria-valuenow={Math.round(at * 100)}
      tabIndex={0}
      onPointerDown={drag}
      onDoubleClick={() => resizeSplit(id, 0.5)}
      onKeyDown={(event) => {
        const step = { ArrowLeft: row && -0.02, ArrowRight: row && 0.02, ArrowUp: !row && -0.02, ArrowDown: !row && 0.02 }[event.key];
        if (!step) return;
        event.preventDefault();
        resizeSplit(id, at + step);
      }}
      className={cn(
        "absolute z-30 m-0 border-0 bg-transparent outline-none before:absolute before:bg-edge hover:before:bg-edge-strong focus-visible:before:bg-ring",
        row ? "w-[7px] -translate-x-[3px] cursor-col-resize before:inset-y-0 before:left-[3px] before:w-px" : "h-[7px] -translate-y-[3px] cursor-row-resize before:inset-x-0 before:top-[3px] before:h-px",
      )}
      style={row ? { left: percent(box.x + box.w * at), top: percent(box.y), height: percent(box.h) } : { top: percent(box.y + box.h * at), left: percent(box.x), width: percent(box.w) }}
    />
  );
}

/** The share of the stage a pane needs to stay usable. */
function useSmallestPane(stage: React.RefObject<HTMLDivElement | null>) {
  const [min, setMin] = useState({ w: 0, h: 0 });
  useEffect(() => {
    if (!stage.current) return;
    // In steps, so dragging an edge doesn't lay everything out on every pixel.
    const share = (need: number, have: number) => (have ? Math.min(1, Math.round((need / have) * 40) / 40) : 0);
    const observer = new ResizeObserver(([{ contentRect }]) => {
      const next = { w: share(300, contentRect.width), h: share(160, contentRect.height) };
      setMin((now) => (now.w === next.w && now.h === next.h ? now : next));
    });
    observer.observe(stage.current);
    return () => observer.disconnect();
  }, [stage]);
  return min;
}

export default function KodeView({ visible }: { visible: boolean }) {
  const { folders, kodeChats, activeChatId, draftProjectId, chatOpens, newChat, selectChat, followThread, isSettingsOpen, chatsLoading } = useKodeWorkspace();
  const { start: startAgent } = useOpenAgent();
  const { statusByChat } = useKodeAgentRuntime();
  const state = usePanes();
  const { panes, tabs, focused } = state;
  const stage = useRef<HTMLDivElement>(null);
  const min = useSmallestPane(stage);
  const { panes: rects, dividers } = useMemo(() => place(state.layout, undefined, min), [state.layout, min]);
  const [dialog, setDialog] = useState<"snapshot" | "file" | null>(null);
  const [dragging, setDragging] = useState<string | null>(null);
  const onScreen = visible && !isSettingsOpen;

  const busy = useRef<(id: string) => boolean>(() => false);
  busy.current = (id) => (statusByChat[id] ?? "idle") !== "idle";

  /** The project of a thread or new thread in a tab. */
  const projectOf = (info: TabInfo | null | undefined) =>
    info?.kind === "draft" ? info.projectId : info?.kind === "thread" ? (kodeChats.find((chat) => chat.id === info.chatId)?.projectId ?? null) : null;

  /* ---- The app's open thread and the pane in focus point at each other ---- */

  const seenOpens = useRef(chatOpens);
  // biome-ignore lint/correctness/useExhaustiveDependencies: `panes` and `focused` re-run it when the focus moves
  useLayoutEffect(() => {
    if (!visible) return;
    if (seenOpens.current !== chatOpens) {
      // Opened or started somewhere else (the sidebar, a notification, a shortcut).
      seenOpens.current = chatOpens;
      updatePanes((now) => (activeChatId ? showThread(now, activeChatId, busy.current) : showDraft(now, draftProjectId)));
    }
    const now = getPanes();
    const { chat: held, active } = now.panes[now.focused];
    const info = held ? now.tabs[held] : null;
    // A file or terminal of another project in front: that's the project you're in.
    const front = active ? now.tabs[active] : null;
    const other = front?.kind === "file" || front?.kind === "terminal" ? folders.find((folder) => folder.path === front.root)?.id : undefined;
    if (other && other !== projectOf(info)) {
      if (activeChatId !== null || draftProjectId !== other) followThread(null, other);
    } else if (info?.kind === "thread" && activeChatId !== info.chatId) followThread(info.chatId, null);
    else if (info?.kind === "draft" && (activeChatId !== null || draftProjectId !== info.projectId)) followThread(null, info.projectId);
  }, [visible, chatOpens, activeChatId, draftProjectId, panes, focused, tabs, folders, kodeChats]);

  // A thread you sent to keeps its tab; a deleted or archived one loses it.
  useEffect(() => {
    for (const [id, status] of Object.entries(statusByChat)) if (status !== "idle") keepThread(id);
  }, [statusByChat]);
  useEffect(() => {
    if (chatsLoading || kodeChats.length === 0) return;
    for (const [id, info] of Object.entries(tabs)) {
      if (info.kind === "thread" && !kodeChats.some((chat) => chat.id === info.chatId)) updatePanes((now) => close(now, id, false));
    }
  }, [kodeChats, tabs, chatsLoading]);

  const projectId = (activeChatId ? kodeChats.find((chat) => chat.id === activeChatId)?.projectId : draftProjectId) ?? null;
  const project = folders.find((folder) => folder.id === projectId) ?? null;
  const root = project?.path ?? null;
  useProjectWatch(root ?? undefined);

  // The app opens on the project you were in last, or the one with the newest thread.
  const started = useRef(false);
  useEffect(() => {
    const last = localStorage.getItem(PROJECT_KEY);
    if (started.current || folders.length === 0 || (!last && chatsLoading)) return;
    started.current = true;
    const draft = getPanes().tabs[DRAFT];
    if (draft?.kind !== "draft" || folders.some((folder) => folder.id === draft.projectId)) return;
    const recent = [...kodeChats].sort((a, b) => b.updatedAt - a.updatedAt).find((chat) => folders.some((folder) => folder.id === chat.projectId));
    const next = folders.find((folder) => folder.id === last) ?? folders.find((folder) => folder.id === recent?.projectId) ?? folders[folders.length - 1];
    updatePanes((now) => ({ ...now, tabs: { ...now.tabs, [DRAFT]: { kind: "draft", projectId: next.id } } }));
  }, [folders, kodeChats, chatsLoading]);
  useEffect(() => {
    if (projectId) localStorage.setItem(PROJECT_KEY, projectId);
  }, [projectId]);

  /* ---- Panel, terminal and diffs ---- */

  const [panelOpen, setPanelOpen] = useFlag(PANEL_KEY);
  const [terminalOpen, setTerminalOpen] = useFlag(TERMINAL_KEY);
  const [panelTab, setPanelTab] = useState<{ tab: PanelTab; path?: string; nonce: number }>();
  const showsDiff = Object.values(panes).some(({ active }) => active && tabs[active]?.kind === "diff");
  const git = useGitStatus(root, onScreen && (panelOpen || showsDiff));

  const showDiff = (path: string | null) => updatePanes((now) => show(now, "diff", { kind: "diff", path }));
  const openFile = (path: string, how?: "keep" | "beside", at = root) => {
    if (!at) return;
    if (how) focusFileTab(fileTab(at, path));
    updatePanes((now) => (how === "beside" ? showBeside(now, fileTab(at, path), { kind: "file", root: at, path, kept: true }) : showFile(now, at, path, how === "keep")));
  };
  /** Into the message box of the thread in the focused pane, else of the first pane with one. */
  const attach = (path: string, isDir: boolean) => {
    updatePanes((now) => {
      const chat = now.panes[now.focused].chat ?? Object.values(now.panes).find((pane) => pane.chat)?.chat;
      if (chat && projectOf(now.tabs[chat]) === projectId) return activate(now, chat);
      return showDraft(now, projectId);
    });
    requestAnimationFrame(() => attachFile(path, isDir));
  };
  const openBrowser = (url: string | null) => openTab("browser", { kind: "browser", initialUrl: url, url });
  const openTerminal = (agent?: { name: string; command: string; logo: string }) => openTab("terminal", { kind: "terminal", root, name: "Terminal", ...agent });

  const [terminalRun, setTerminalRun] = useState<TerminalRun & { nonce: number; root: string | null }>();
  const runHere = (run: TerminalRun) => {
    setTerminalOpen(true);
    setTerminalRun((now) => ({ ...run, root, nonce: (now?.nonce ?? 0) + 1 }));
  };

  const requests = useRef({ showDiff, setPanelOpen, setTerminalOpen, runHere });
  requests.current = { showDiff, setPanelOpen, setTerminalOpen, runHere };
  useEffect(() => onRunInTerminal((run) => requests.current.runHere(run)), []);
  useEffect(() => onOpenDiff((path) => requests.current.showDiff(path)), []);
  useEffect(
    () =>
      onOpenPanel(({ tab, path }) => {
        if (tab === "terminal") return requests.current.setTerminalOpen(true);
        requests.current.setPanelOpen(true);
        setPanelTab((now) => ({ tab, path, nonce: (now?.nonce ?? 0) + 1 }));
      }),
    [],
  );

  /* ---- Panes ---- */

  const closeTabs = async (ids: string[], then?: (now: Panes) => Panes) => {
    const unsaved = ids.filter(isUnsaved);
    if (!(await saveOrDiscard(unsaved))) return;
    for (const id of unsaved) {
      const info = getPanes().tabs[id];
      if (info?.kind === "file") forgetDraft(info.root, info.path);
    }
    updatePanes((now) => {
      const next = ids.reduce((state, id) => close(state, id, true, projectId), now);
      return then ? then(next) : next;
    });
  };
  const closeTab = (id: string) => void closeTabs([id]);
  const other = (): { id: string; info: TabInfo } => (getPanes().tabs[DRAFT] ? { id: newTabId("terminal"), info: { kind: "terminal", root, name: "Terminal" } } : { id: DRAFT, info: { kind: "draft", projectId } });
  const splitPane = (pane: string, dir: SplitDirection, tab?: string) => updatePanes((now) => (tab ? splitWith(now, pane, dir, tab) : split(now, pane, dir, other())));
  const actionsFor = (pane: string): PaneActions => ({
    select: (tab) => updatePanes((now) => activate(now, tab)),
    close: closeTab,
    closeOthers: (tab) => void closeTabs(panes[pane].tabs.filter((id) => id !== tab), (now) => activate(now, tab)),
    keep: keepTab,
    split: (dir, tab) => splitPane(pane, dir, tab),
    drop: (tab, before) => {
      setDragging(null);
      updatePanes((now) => move(now, tab, pane, before));
    },
    newThread: () => {
      updatePanes((now) => focusPane(now, pane));
      newChat(projectId);
    },
    open: (kind) => {
      updatePanes((now) => focusPane(now, pane));
      if (kind === "file") setDialog("file");
      else if (kind === "browser") openBrowser(null);
      else openTerminal();
    },
    openAgent: (agent) => {
      updatePanes((now) => focusPane(now, pane));
      openTerminal(agent);
    },
  });
  const step = (by: number) => {
    const ids = Object.keys(rects);
    if (ids.length < 2) return false;
    updatePanes((now) => focusPane(now, ids[(ids.indexOf(now.focused) + by + ids.length) % ids.length]));
  };

  useKeybinding("kode.newChat", () => startAgent(visible ? projectId : undefined));
  useKeybinding("kode.snapshot", () => visible && isMac && getSettings().snapshotsEnabled && setDialog("snapshot"));
  useKeybinding("file.goTo", () => (onScreen && root ? setDialog("file") : false));
  useKeybinding("app.panel", () => (onScreen ? setPanelOpen(!panelOpen) : false));
  useKeybinding("app.terminal", () => (onScreen ? setTerminalOpen(!terminalOpen) : false));
  useKeybinding("pane.splitRight", () => (onScreen ? splitPane(focused, "row") : false));
  useKeybinding("pane.splitDown", () => (onScreen ? splitPane(focused, "column") : false));
  const cycle = (by: number) => {
    const { tabs: order, active } = panes[focused];
    if (order.length < 2 || !active) return false;
    updatePanes((now) => activate(now, order[(order.indexOf(active) + by + order.length) % order.length]));
  };
  // The tabs you looked at, for back and forward. A closed one is skipped.
  const seen = useRef<{ tabs: string[]; at: number }>({ tabs: [], at: -1 });
  const front = panes[focused].active;
  useEffect(() => {
    const { tabs: past, at } = seen.current;
    if (!front || past[at] === front) return;
    seen.current = { tabs: [...past.slice(0, at + 1), front].slice(-50), at: Math.min(at + 1, 49) };
  }, [front]);
  const revisit = (by: number) => {
    // Shells use these keys themselves.
    if (!onScreen || document.activeElement?.closest(".xterm")) return false;
    const { tabs: past } = seen.current;
    let at = seen.current.at + by;
    while (past[at] && !tabs[past[at]]) at += by;
    if (!past[at]) return false;
    seen.current.at = at;
    updatePanes((now) => activate(now, past[at]));
  };
  useKeybinding("tab.next", () => (onScreen ? cycle(1) : false));
  useKeybinding("tab.previous", () => (onScreen ? cycle(-1) : false));
  useKeybinding("tab.back", () => revisit(-1));
  useKeybinding("tab.forward", () => revisit(1));
  useKeybinding("pane.next", () => (onScreen ? step(1) : false));
  useKeybinding("pane.previous", () => (onScreen ? step(-1) : false));
  useKeybinding("pane.terminal", () => (onScreen ? void openTerminal() : false));
  useKeybinding("pane.browser", () => (onScreen ? void openBrowser(null) : false));
  // ⌘W. With only a new thread left, the menu's Close Window gets it.
  useKeybinding("kode.closeTab", () => {
    const active = panes[focused].active;
    if (!onScreen || !active || (active === DRAFT && Object.keys(tabs).length === 1)) return false;
    closeTab(active);
    return true;
  });
  useKeybinding("kode.reopenTab", () => (onScreen ? updatePanes((now) => reopen(now, (info) => info.kind !== "thread" || kodeChats.some((chat) => chat.id === info.chatId))) : false));

  const selectFrom = useCallback(
    (pane: string, chatId: string) => {
      const now = getPanes();
      const holdsDraft = now.panes[pane]?.chat === DRAFT;
      if (holdsDraft) updatePanes((current) => adopt(current, chatId));
      // Sent from a pane you have since left: it stays where it is.
      if (holdsDraft && now.focused !== pane) return;
      selectChat(chatId);
    },
    [selectChat],
  );

  const several = Object.keys(rects).length > 1;
  const frontInfo = front ? tabs[front] : null;
  return (
    <div className="flex min-h-0 w-full flex-1 overflow-hidden">
      {visible ? <TextAnnotator /> : null}
      {dialog === "snapshot" ? (
        <SnapshotDialog projectId={projectId} projectPath={root} onClose={() => setDialog(null)} />
      ) : dialog === "file" && root ? (
        <QuickOpen
          root={root}
          onClose={() => setDialog(null)}
          onPick={(path) => {
            setDialog(null);
            openFile(path, "keep");
          }}
        />
      ) : null}
      <div className="flex h-full min-w-0 flex-1 flex-col">
        <div ref={stage} className="relative min-h-0 flex-1 overflow-hidden">
          {Object.entries(rects).map(([id, rect]) => {
            const atRight = rect.x + rect.w > 0.999;
            const atTop = rect.y < 0.001;
            return (
              // biome-ignore lint/a11y/noStaticElementInteractions: clicking a strip focuses its pane; ⌥⌘← → do it from the keyboard
              <div key={id} onPointerDownCapture={() => updatePanes((now) => focusPane(now, id))} className="absolute" style={{ ...boxOf(rect), height: STRIP }}>
                <ViewHeader corner={atTop && rect.x < 0.001}>
                  <PaneTabs
                    pane={panes[id]}
                    tabs={tabs}
                    chats={kodeChats}
                    focused={!several || focused === id}
                    actions={actionsFor(id)}
                    onDragging={(tab) => {
                      setDragging(tab);
                      // Pages are native views above the app; they step aside while you drag.
                      setPanelResizing(tab !== null);
                    }}
                    terminal={atTop && atRight ? { open: terminalOpen, toggle: () => setTerminalOpen(!terminalOpen) } : undefined}
                    panel={atTop && atRight && !panelOpen ? { toggle: () => setPanelOpen(true) } : undefined}
                  />
                </ViewHeader>
              </div>
            );
          })}

          {Object.entries(panes).map(([id, pane]) => {
            if (!pane.chat || !rects[id]) return null;
            const info = tabs[pane.chat];
            const shown = pane.active === pane.chat;
            return (
              <PaneBody key={id} pane={id} rect={rects[id]} shown={shown}>
                <ChatPane pane={id} chatId={info?.kind === "thread" ? info.chatId : null} projectId={info?.kind === "draft" ? info.projectId : null} inFront={visible && focused === id} onSelect={selectFrom} />
              </PaneBody>
            );
          })}

          {Object.entries(panes).flatMap(([id, pane]) =>
            pane.tabs.map((tab) => {
              const info = tabs[tab];
              const rect = rects[id];
              if (!rect || !info || info.kind === "thread" || info.kind === "draft") return null;
              const shown = pane.active === tab;
              return (
                <PaneBody key={tab} pane={id} rect={rect} shown={shown} inset={info.kind === "browser"}>
                  {info.kind === "terminal" ? (
                    <TerminalView cwd={info.root} command={info.command} visible={shown && onScreen && focused === id} onTitle={info.logo ? undefined : (name) => patchTab<"terminal">(tab, { name })} onExit={() => updatePanes((now) => close(now, tab, false, projectId))} />
                  ) : info.kind === "browser" ? (
                    <BrowserTab label={tab} active={shown && onScreen} initialUrl={info.initialUrl} onUrlChange={(url) => patchTab<"browser">(tab, { url })} />
                  ) : info.kind === "file" ? (
                    <FileView root={info.root} path={info.path} active={shown && onScreen && focused === id} onOpenFile={(path) => openFile(path, undefined, info.root)} />
                  ) : root ? (
                    <DiffPane root={root} status={git.status} path={info.path} onPath={showDiff} onOpenFile={(path) => openFile(path, "keep")} />
                  ) : (
                    <p className="m-auto px-6 text-center text-body text-muted-foreground">Open a project folder to see its changes.</p>
                  )}
                </PaneBody>
              );
            }),
          )}

          {dividers.map((divider) => (
            <PaneDivider key={divider.id} divider={divider} stage={stage} />
          ))}

          {dragging
            ? Object.entries(rects).map(([id, rect]) => (
                <div key={id} className="absolute" style={boxOf(rect, STRIP)}>
                  <PaneDrop
                    onMove={(tab) => actionsFor(id).drop(tab)}
                    onSplit={(tab, dir, before) => {
                      setDragging(null);
                      updatePanes((now) => splitWith(now, id, dir, tab, before));
                    }}
                  />
                </div>
              ))
            : null}
        </div>
        <BackgroundRuns />
        <BottomTerminal open={terminalOpen} visible={onScreen} root={root} run={terminalRun} onClose={() => setTerminalOpen(false)} />
      </div>

      <WorkspacePanel
        open={panelOpen}
        visible={onScreen}
        onClose={() => setPanelOpen(false)}
        projectName={project?.name ?? null}
        projectPath={root}
        git={git}
        request={panelTab}
        currentFile={frontInfo?.kind === "file" && frontInfo.root === root ? frontInfo.path : null}
        onOpenFile={openFile}
        onAttachFile={attach}
        onOpenBrowserTab={openBrowser}
      />
    </div>
  );
}

/** Asks about edits that aren't saved. False when you'd rather keep the tabs open. */
async function saveOrDiscard(ids: string[]): Promise<boolean> {
  const files = ids.map((id) => getPanes().tabs[id]).filter((info) => info?.kind === "file");
  if (files.length === 0) return true;
  const names = files.map(({ path }) => path.split("/").pop());
  return confirm({
    title: files.length === 1 ? `Save your changes to ${names[0]}?` : `Save your changes to ${files.length} files?`,
    body: files.length === 1 ? "They are lost if you don't." : `${names.join(", ")}. They are lost if you don't.`,
    action: "Don't save",
    first: {
      action: files.length === 1 ? "Save" : "Save all",
      run: async () => {
        const { findDocument } = await import("@/components/editor/monaco/documents");
        const saved = await Promise.all(files.map(({ root, path }) => findDocument(root, path)?.save() ?? true));
        return saved.every(Boolean);
      },
    },
  });
}

/** The part of a pane under its tabs. Hidden ones stay mounted. */
function PaneBody({ pane, rect, shown, inset, children }: { pane: string; rect: Rect; shown: boolean; /** Leaves the dividers free of a native page. */ inset?: boolean; children: React.ReactNode }) {
  const focus = () => updatePanes((now) => focusPane(now, pane));
  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: working in a pane focuses it
    <div
      onPointerDownCapture={focus}
      onFocusCapture={focus}
      className={cn("absolute flex flex-col overflow-hidden", !shown && "pointer-events-none invisible")}
      style={{ ...boxOf(rect, STRIP), ...(inset ? { paddingLeft: rect.x > 0 ? 4 : 0, paddingRight: rect.x + rect.w < 0.999 ? 4 : 0, paddingBottom: rect.y + rect.h < 0.999 ? 4 : 0 } : null) }}
    >
      {children}
    </div>
  );
}

function ChatPane({ pane, chatId, projectId, inFront, onSelect }: { pane: string; chatId: string | null; projectId: string | null; inFront: boolean; onSelect: (pane: string, chatId: string) => void }) {
  const select = useCallback((id: string) => onSelect(pane, id), [pane, onSelect]);
  return (
    <KodePaneScope chatId={chatId} draftProjectId={projectId} inFront={inFront} onSelectChat={select}>
      <ViewErrorBoundary name="kode" resetKey={chatId ?? ""}>
        <PlanView />
      </ViewErrorBoundary>
    </KodePaneScope>
  );
}

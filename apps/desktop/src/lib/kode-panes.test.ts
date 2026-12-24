import { describe, expect, test } from "bun:test";
import { activate, adopt, close, DRAFT, emptyPanes, fileTab, filesUnder, forDisk, fromDisk, keep, move, type Panes, paneOf, place, renameFiles, reopen, show, showBeside, showDraft, showFile, showThread, split, splitWith, threadTab } from "./kode-panes";

const changes = { kind: "diff", path: null } as const;
const thread = (chatId: string) => ({ kind: "thread", chatId, kept: true }) as const;
const terminal = { id: "terminal-1", info: { kind: "terminal", root: "/p", name: "Terminal" } as const };
const tabsIn = (state: Panes, pane = state.focused) => state.panes[pane].tabs;
const right = (state: Panes) => Object.keys(state.panes).find((id) => id !== "main") as string;

describe("threads as tabs", () => {
  test("the draft becomes the thread you open, and a preview is replaced", () => {
    let state = showThread(emptyPanes(), "a");
    expect(tabsIn(state)).toEqual(["thread:a"]);
    state = showThread(state, "b");
    expect(tabsIn(state)).toEqual(["thread:b"]);
    state = showThread(keep(state, threadTab("b")), "c");
    expect(tabsIn(state)).toEqual(["thread:b", "thread:c"]);
    expect(state.panes.main.chat).toBe("thread:c");
  });

  test("a running preview stays", () => {
    const state = showThread(showThread(emptyPanes(), "a"), "b", (id) => id === "a");
    expect(tabsIn(state)).toEqual(["thread:a", "thread:b"]);
  });

  test("closing moves to the neighbour, and the last tab leaves a new thread", () => {
    let state = keep(showThread(emptyPanes(), "a"), threadTab("a"));
    state = keep(showThread(state, "b"), threadTab("b"));
    state = activate(state, "thread:a");
    state = close(state, "thread:a");
    expect(state.panes.main.active).toBe("thread:b");
    state = close(state, "thread:b");
    expect(state.panes.main).toEqual({ tabs: [DRAFT], active: DRAFT, chat: DRAFT });
    expect(state.tabs[DRAFT]).toEqual({ kind: "draft", projectId: null });
    state = reopen(state, (info) => info.kind !== "thread" || info.chatId !== "b");
    expect(state.panes.main.active).toBe("thread:a");
  });

  test("the chat stays behind a file, and returns to the front", () => {
    let state = show(showThread(emptyPanes(), "a"), "diff", changes);
    expect(state.panes.main).toMatchObject({ active: "diff", chat: "thread:a" });
    state = close(state, "diff");
    expect(state.panes.main.active).toBe("thread:a");
  });
});

describe("splits", () => {
  test("the front tab moves over; a lone one gets something beside it", () => {
    let state = split(showThread(emptyPanes(), "a"), "main", "row", terminal);
    const pane = right(state);
    expect(state.focused).toBe(pane);
    expect(tabsIn(state, pane)).toEqual(["terminal-1"]);
    expect(tabsIn(state, "main")).toEqual(["thread:a"]);
    expect(place(state.layout).panes).toEqual({ main: { x: 0, y: 0, w: 0.5, h: 1 }, [pane]: { x: 0.5, y: 0, w: 0.5, h: 1 } });
    // Opening a thread that is showing elsewhere goes to it.
    state = showThread(state, "a");
    expect(state.focused).toBe("main");
    // An emptied pane closes.
    state = close(state, "terminal-1");
    expect(state.layout).toBe("main");
    expect(Object.keys(state.panes)).toEqual(["main"]);
  });

  test("a new thread opens in the focused pane, or where the draft already is", () => {
    let state = split(showThread(emptyPanes(), "a"), "main", "column", { id: DRAFT, info: { kind: "draft", projectId: "p" } });
    const pane = right(state);
    expect(state.panes[pane].chat).toBe(DRAFT);
    state = showDraft(activate(state, "thread:a"), "q");
    expect(state.focused).toBe(pane);
    expect(state.tabs[DRAFT]).toEqual({ kind: "draft", projectId: "q" });
    state = showThread(state, "b");
    expect(tabsIn(state, pane)).toEqual(["thread:b"]);
    expect(tabsIn(state, "main")).toEqual(["thread:a"]);
  });

  test("a sent draft becomes its thread where it is, without taking focus", () => {
    let state = split(showThread(emptyPanes(), "a"), "main", "row", { id: DRAFT, info: { kind: "draft", projectId: "p" } });
    const pane = right(state);
    state = adopt(activate(state, "thread:a"), "new");
    expect(state.focused).toBe("main");
    expect(state.panes[pane]).toEqual({ tabs: ["thread:new"], active: "thread:new", chat: "thread:new" });
    expect(state.tabs[DRAFT]).toBeUndefined();
    expect(state.tabs["thread:new"]).toMatchObject({ kept: true });
    // Its last tab closing leaves a new thread in the same project.
    expect(close(close(state, "thread:new"), "thread:a", true, "p").tabs[DRAFT]).toEqual({ kind: "draft", projectId: "p" });
  });

  test("open beside keeps what you had", () => {
    let state = showBeside(showThread(emptyPanes(), "a"), threadTab("b"), thread("b"));
    expect(tabsIn(state, "main")).toEqual(["thread:a"]);
    expect(tabsIn(state)).toEqual(["thread:b"]);
    state = showBeside(state, threadTab("a"), thread("a"));
    expect(state.focused).toBe("main");
  });

  test("dragging a tab reorders it, moves it, or splits a pane with it", () => {
    let state = emptyPanes();
    for (const id of ["a", "b", "c"]) state = keep(showThread(state, id), threadTab(id));
    state = move(state, "thread:a", "main", "thread:c");
    expect(tabsIn(state)).toEqual(["thread:b", "thread:c", "thread:a"]);
    state = move(state, "thread:a", "main", "thread:b");
    expect(tabsIn(state)).toEqual(["thread:a", "thread:b", "thread:c"]);
    state = splitWith(state, "main", "row", "thread:b", true);
    const pane = right(state);
    expect(place(state.layout).panes[pane].x).toBe(0);
    state = move(state, "thread:b", "main");
    expect(state.layout).toBe("main");
    expect(tabsIn(state)).toEqual(["thread:a", "thread:c", "thread:b"]);
    expect(splitWith(state, "main", "row", "nope")).toBe(state);
  });
});

test("a restart keeps threads and drops shells and pages", () => {
  let state = split(showThread(emptyPanes(), "a"), "main", "row", terminal);
  state = show(state, "browser-1", { kind: "browser", initialUrl: null, url: null });
  const back = fromDisk(JSON.parse(JSON.stringify(forDisk(state))));
  expect(back.layout).toBe("main");
  expect(tabsIn(back)).toEqual(["thread:a"]);
  expect(paneOf(back, "terminal-1")).toBeNull();
  expect(fromDisk({ layout: "main", panes: { main: { tabs: ["gone"] } }, tabs: {} })).toEqual(emptyPanes());
  expect(fromDisk("junk")).toEqual(emptyPanes());
});

describe("small windows", () => {
  const split = (at: number) => ({ id: "s", dir: "row", at, a: "left", b: "right" }) as const;
  test("a pane never gets smaller than it can be used at", () => {
    expect(place(split(0.85), undefined, { w: 0.4, h: 0 }).panes.right.w).toBeCloseTo(0.4);
    expect(place(split(0.1), undefined, { w: 0.3, h: 0 }).panes.left.w).toBeCloseTo(0.3);
    expect(place(split(0.5), undefined, { w: 0.3, h: 0.9 }).panes.left.w).toBe(0.5);
  });
  test("with no room for all of them, they share evenly", () => {
    const three = { id: "t", dir: "row", at: 0.5, a: "one", b: { id: "u", dir: "row", at: 0.8, a: "two", b: "three" } } as const;
    for (const pane of Object.values(place(three, undefined, { w: 0.5, h: 0 }).panes)) expect(pane.w).toBeCloseTo(1 / 3);
  });
});

describe("files as tabs", () => {
  const start = () => showFile(showThread(emptyPanes(), "a"), "/p", "src/one.ts");

  test("a file you only looked at is replaced by the next; one you kept stays", () => {
    let state = showFile(start(), "/p", "src/two.ts");
    expect(tabsIn(state)).toEqual(["thread:a", "file:/p/src/two.ts"]);
    state = showFile(keep(state, fileTab("/p", "src/two.ts")), "/p", "README.md");
    expect(tabsIn(state)).toEqual(["thread:a", "file:/p/src/two.ts", "file:/p/README.md"]);
    expect(state.panes.main).toMatchObject({ active: "file:/p/README.md", chat: "thread:a" });
  });

  test("opening an open file goes to it, and keeps it when asked", () => {
    let state = activate(start(), "thread:a");
    state = showFile(state, "/p", "src/one.ts", true);
    expect(state.panes.main.active).toBe("file:/p/src/one.ts");
    expect(state.tabs["file:/p/src/one.ts"]).toMatchObject({ kept: true });
  });

  test("tabs follow a renamed folder, and only inside that project", () => {
    let state = keep(start(), fileTab("/p", "src/one.ts"));
    state = showFile(state, "/other", "src/one.ts", true);
    state = activate(state, fileTab("/p", "src/one.ts"));
    state = renameFiles(state, "/p", "src", "lib");
    expect(tabsIn(state)).toEqual(["thread:a", "file:/p/lib/one.ts", "file:/other/src/one.ts"]);
    expect(state.panes.main.active).toBe("file:/p/lib/one.ts");
    expect(state.tabs["file:/p/lib/one.ts"]).toMatchObject({ path: "lib/one.ts", root: "/p" });
    expect(filesUnder(state, "/p", "lib")).toEqual(["file:/p/lib/one.ts"]);
    expect(filesUnder(state, "/p", "li")).toEqual([]);
  });

  test("files come back after a restart; tabs of an unknown kind don't", () => {
    const state = showFile(emptyPanes(), "/p", "a.ts", true);
    expect(fromDisk(JSON.parse(JSON.stringify(forDisk(state)))).tabs["file:/p/a.ts"]).toMatchObject({ path: "a.ts" });
    const old = { ...state, tabs: { ...state.tabs, "file:/p/a.ts": { kind: "files", path: null } } };
    expect(Object.keys(fromDisk(old).tabs)).toEqual([DRAFT]);
  });
});

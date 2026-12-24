import { expect, test } from "bun:test";
import { homeOf, projectNameOf, rememberHome, withoutWorktrees, worktreeLabel } from "./kode-worktree-home";

const app = { id: "a", name: "My app", path: "/code/app" };
const site = { id: "s", name: "site", path: "/code/mono/site" };
const byName = { id: "w1", name: "kode-fix-x1y2", path: "/home/me/.kontinue/worktrees/app/kode-fix-x1y2" };
const inMono = { id: "w2", name: "site", path: "/home/me/.kontinue/worktrees/mono/kode-new-a1b2/site" };
const orphan = { id: "w3", name: "kode-old", path: "/home/me/.kontinue/worktrees/gone/kode-old" };
const all = [app, site, byName, inMono, orphan];

test("worktrees belong to the project they came from", () => {
  rememberHome(inMono.path, site.path);
  expect(homeOf(byName, all)).toBe(app);
  expect(homeOf(inMono, all)).toBe(site);
  expect(homeOf(app, all)).toBe(app);
  expect(projectNameOf("w1", all)).toBe("My app");
  expect(projectNameOf(null, all)).toBeUndefined();
});

test("a worktree made from a worktree has the same project", () => {
  const nested = { id: "w4", name: "kode-sub", path: "/home/me/.kontinue/worktrees/mono/kode-sub/site" };
  rememberHome(nested.path, inMono.path);
  expect(homeOf(nested, [...all, nested])).toBe(site);
});

test("only a worktree whose project isn't open stands alone", () => {
  expect(withoutWorktrees(all)).toEqual([app, site, orphan]);
  expect(worktreeLabel(byName.path)).toBe("fix-x1y2");
  expect(worktreeLabel(app.path)).toBeNull();
});

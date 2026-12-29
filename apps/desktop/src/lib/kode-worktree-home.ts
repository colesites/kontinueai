// A worktree is one more place to work on a project, not another project: its
// threads are listed under the project it was made from.

import { deviceStore, onDeviceChange } from "@/lib/device-store";
import { branchPrefix, isWorktreePath } from "./kode-branches";

type Place = { path: string; name: string };

const KEY = "kontinue.worktree-homes";
const load = (): Record<string, string> => {
  try {
    return JSON.parse(deviceStore.getItem(KEY) ?? "{}") as Record<string, string>;
  } catch {
    return {};
  }
};
let homes = load();
// New worktrees are noted by Rust, which makes them (src-tauri/src/worktrees.rs).
onDeviceChange(KEY, () => {
  homes = load();
});

/** Remember which project a new worktree belongs to. */
export function rememberHome(worktree: string, project: string) {
  if (worktree === project) return;
  // Made from inside another worktree: same project.
  homes[worktree] = homes[project] ?? project;
  try {
    deviceStore.setItem(KEY, JSON.stringify(homes));
  } catch {
    // Kept for this session; the folder names still tell.
  }
}

const parts = (path: string) => path.replace(/[\\/]+$/, "").split(/[\\/]/);

/** The project folder a worktree belongs to, or the folder itself. */
export function homeOf<T extends Place>(folder: T, folders: readonly T[]): T {
  if (!isWorktreePath(folder.path)) return folder;
  const known = folders.find((item) => item.path === homes[folder.path]);
  if (known) return known;
  // Laid out as <base>/<repo>/<branch>.
  const repo = parts(folder.path).at(-2);
  return folders.find((item) => !isWorktreePath(item.path) && parts(item.path).at(-1) === repo) ?? folder;
}

/** The projects someone opened, without their worktrees. */
export const withoutWorktrees = <T extends Place>(folders: readonly T[]): T[] => folders.filter((folder) => homeOf(folder, folders) === folder);

/** The name to show for a thread's folder: its project's. */
export function projectNameOf<T extends Place & { id: string }>(id: string | null | undefined, folders: readonly T[]): string | undefined {
  const folder = folders.find((item) => item.id === id);
  return folder && homeOf(folder, folders).name;
}

/** Its branch, short enough for a sidebar card. */
export function worktreeLabel(path: string): string | null {
  if (!isWorktreePath(path)) return null;
  const leaf = parts(path).at(-1) ?? "";
  const prefix = branchPrefix().replace(/\//g, "-");
  return prefix && leaf.startsWith(prefix) ? leaf.slice(prefix.length) : leaf;
}

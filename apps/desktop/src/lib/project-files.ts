// Every file of a project, for finding one by typing part of its path.

import { invoke } from "@tauri-apps/api/core";
import { useEffect, useMemo, useState } from "react";
import { onProjectChanged } from "@/lib/project-watch";

const cache = new Map<string, { at: number; files: string[] }>();
const CACHE_MS = 20_000;

onProjectChanged((change) => {
  if (change.structure || change.overflow) cache.delete(change.root);
});

/** Subsequence match; higher is better, null when it doesn't match. */
export function scorePath(path: string, query: string): number | null {
  if (!query) return 0;
  const lowerPath = path.toLowerCase();
  const name = lowerPath.slice(lowerPath.lastIndexOf("/") + 1);
  const q = query.toLowerCase().replace(/\s+/g, "");
  let score = 0;
  let from = 0;
  let previous = -2;
  for (const char of q) {
    const index = lowerPath.indexOf(char, from);
    if (index === -1) return null;
    if (index === previous + 1) score += 5; // consecutive
    const before = lowerPath[index - 1];
    if (index === 0 || before === "/" || before === "." || before === "-" || before === "_") score += 4; // word start
    score -= Math.min(index - from, 10) * 0.1;
    previous = index;
    from = index + 1;
  }
  if (name.includes(q)) score += 20 + (name.startsWith(q) ? 10 : 0);
  return score - path.length * 0.01;
}

/** The best matches for `query`, null while the list loads. Nothing is read until `wanted`. */
export function useProjectFiles(root: string, query: string, { limit, wanted = true }: { limit: number; wanted?: boolean }): string[] | null {
  const [files, setFiles] = useState<string[] | null>(() => cache.get(root)?.files ?? null);
  useEffect(() => {
    if (!wanted) return;
    const cached = cache.get(root);
    if (cached && Date.now() - cached.at < CACHE_MS) {
      setFiles(cached.files);
      return;
    }
    let cancelled = false;
    invoke<string[]>("kode_list_project_files", { root })
      .then((list) => {
        cache.set(root, { at: Date.now(), files: list });
        if (!cancelled) setFiles(list);
      })
      .catch(() => !cancelled && setFiles([]));
    return () => {
      cancelled = true;
    };
  }, [root, wanted]);
  return useMemo(() => {
    if (!files) return null;
    const wantedPath = query.trim();
    if (!wantedPath) return files.slice(0, limit);
    const scored: Array<[string, number]> = [];
    for (const path of files) {
      const score = scorePath(path, wantedPath);
      if (score !== null) scored.push([path, score]);
    }
    scored.sort((a, b) => b[1] - a[1]);
    return scored.slice(0, limit).map(([path]) => path);
  }, [files, query, limit]);
}

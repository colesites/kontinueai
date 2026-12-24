// The diff tab in the main area: one changed file with its neighbours a key
// away, or every change in one scroll.

import { ChevronDown, ChevronUp, Columns2, Loader2, Pilcrow, Rows2, SquareArrowOutUpRight } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { DiffView } from "@/components/panel/DiffView";
import { errorText, type GitFileChange, gitDiff, type GitStatus } from "@/components/panel/panel-api";
import { Counts } from "@/components/panel/SourceControlTab";
import { updateSettings, useAppSettings } from "@/lib/app-settings";
import { useReview } from "@/lib/kode-review";
import { cn } from "@/lib/utils";

const iconButton = "grid size-7 shrink-0 place-items-center rounded-lg text-muted-foreground transition-colors row-hover hover:text-foreground disabled:opacity-35 aria-pressed:text-foreground";

function FileDiffBody({ root, file, className }: { root: string; file: GitFileChange; className?: string }) {
  const { diffHideWhitespace, diffLayout } = useAppSettings();
  const review = useReview(root);
  const [diff, setDiff] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const box = useRef<HTMLDivElement>(null);
  const [near, setNear] = useState(false);
  useEffect(() => {
    const node = box.current;
    if (!node) return;
    // Files far down the page load when you get close to them.
    const observer = new IntersectionObserver(([entry]) => entry.isIntersecting && setNear(true), { rootMargin: "800px" });
    observer.observe(node);
    return () => observer.disconnect();
  }, []);
  // biome-ignore lint/correctness/useExhaustiveDependencies: new counts mean the file changed again
  useEffect(() => {
    if (!near) return;
    let live = true;
    gitDiff(root, file.path, file.status === "untracked", diffHideWhitespace).then(
      (text) => live && (setDiff(text), setError(null)),
      (reason) => live && setError(errorText(reason)),
    );
    return () => {
      live = false;
    };
  }, [near, root, file.path, file.status, file.additions, file.deletions, diffHideWhitespace]);
  return (
    <div ref={box} className={cn("min-h-16", className)}>
      {error ? (
        <p className="px-4 py-3 text-label text-danger">{error}</p>
      ) : diff === null ? (
        <Loader2 size={14} className="m-4 animate-spin text-faint" />
      ) : (
        <DiffView path={file.path} diff={diff} split={diffLayout === "split"} root={root} findings={review?.findings.filter((finding) => finding.file === file.path && finding.state === "open")} />
      )}
    </div>
  );
}

export function DiffPane({ root, status, path, onPath, onOpenFile }: { root: string; status: GitStatus | null; path: string | null; onPath: (path: string | null) => void; onOpenFile: (path: string) => void }) {
  const { diffHideWhitespace, diffLayout } = useAppSettings();
  const files = status?.files ?? [];
  const index = files.findIndex((file) => file.path === path);
  const file = index >= 0 ? files[index] : null;
  const [folded, setFolded] = useState<ReadonlySet<string>>(new Set());
  const step = (by: number) => {
    const next = files[index + by];
    if (next) onPath(next.path);
  };
  const slash = path?.lastIndexOf("/") ?? -1;

  return (
    <div className="@container/diff flex min-h-0 flex-1 flex-col">
      <div className="flex h-10 shrink-0 items-center gap-0.5 border-b border-edge pr-2 pl-4 whitespace-nowrap">
        {path ? (
          <p title={path} className="flex min-w-0 items-baseline gap-2 text-body">
            <span className="truncate">{path.slice(slash + 1)}</span>
            <span className="min-w-0 shrink-[4] truncate text-label text-faint @max-[30rem]/diff:hidden">{path.slice(0, Math.max(0, slash))}</span>
          </p>
        ) : (
          <p className="text-body">All changes</p>
        )}
        <span className="ml-3 shrink-0">
          <Counts additions={file?.additions ?? (path ? 0 : (status?.additions ?? 0))} deletions={file?.deletions ?? (path ? 0 : (status?.deletions ?? 0))} />
        </span>
        <div className="flex-1" />
        {path ? (
          <>
            <button type="button" title="Previous file" aria-label="Previous file" disabled={index <= 0} onClick={() => step(-1)} className={iconButton}>
              <ChevronUp size={15} />
            </button>
            <button type="button" title="Next file" aria-label="Next file" disabled={index < 0 || index >= files.length - 1} onClick={() => step(1)} className={iconButton}>
              <ChevronDown size={15} />
            </button>
            <button type="button" title="Open the file" aria-label="Open the file" disabled={file?.status === "deleted"} onClick={() => onOpenFile(path)} className={iconButton}>
              <SquareArrowOutUpRight size={13} />
            </button>
            <button type="button" onClick={() => onPath(null)} className="h-7 shrink-0 rounded-lg px-2 text-label text-muted-foreground row-hover hover:text-foreground @max-[26rem]/diff:hidden">
              View all
            </button>
          </>
        ) : null}
        <button type="button" title={diffHideWhitespace ? "Show whitespace changes" : "Hide whitespace changes"} aria-label="Hide whitespace changes" aria-pressed={diffHideWhitespace} onClick={() => updateSettings({ diffHideWhitespace: !diffHideWhitespace })} className={cn(iconButton, "@max-[26rem]/diff:hidden")}>
          <Pilcrow size={13} />
        </button>
        <button type="button" title={diffLayout === "split" ? "Stacked" : "Side by side"} aria-label={diffLayout === "split" ? "Stacked" : "Side by side"} onClick={() => updateSettings({ diffLayout: diffLayout === "split" ? "stacked" : "split" })} className={iconButton}>
          {diffLayout === "split" ? <Rows2 size={14} /> : <Columns2 size={14} />}
        </button>
      </div>
      <div className="min-h-0 flex-1 overflow-y-auto">
        {path ? (
          file ? (
            <FileDiffBody key={path} root={root} file={file} className="pt-1" />
          ) : (
            <p className="px-4 py-3 text-body text-muted-foreground">{status ? "This file no longer has changes." : "Loading"}</p>
          )
        ) : files.length === 0 ? (
          <p className="px-4 py-3 text-body text-muted-foreground">{status ? "No changes." : "Loading"}</p>
        ) : (
          files.map((item) => {
            const cut = item.path.lastIndexOf("/");
            const closed = folded.has(item.path);
            return (
              <section key={item.path} className="border-b border-edge">
                <button
                  type="button"
                  aria-expanded={!closed}
                  onClick={() => {
                    const next = new Set(folded);
                    if (!next.delete(item.path)) next.add(item.path);
                    setFolded(next);
                  }}
                  className="sticky top-0 z-20 flex h-9 w-full items-center gap-2 bg-pane px-4 text-left text-body"
                >
                  <ChevronDown size={13} className={cn("shrink-0 text-faint transition-transform", closed && "-rotate-90")} />
                  <span className="shrink-0">{item.path.slice(cut + 1)}</span>
                  <span className="min-w-0 flex-1 truncate text-label text-faint">{item.path.slice(0, Math.max(0, cut))}</span>
                  <Counts additions={item.additions} deletions={item.deletions} />
                </button>
                {closed ? null : <FileDiffBody root={root} file={item} />}
              </section>
            );
          })
        )}
      </div>
    </div>
  );
}

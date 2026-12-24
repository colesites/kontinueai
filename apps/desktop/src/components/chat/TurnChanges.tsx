// The files a turn changed, under its reply. A file opens its diff.

import { useState } from "react";
import { Counts } from "@/components/panel/SourceControlTab";
import type { TurnChange } from "@/lib/kode-checkpoints";
import { openDiff, openPanel } from "@/lib/kode-panel";

const SHOWN = 5;
const link = "h-7 rounded-lg px-2 text-label text-muted-foreground transition-colors row-hover hover:text-foreground";

export function TurnChanges({ changes }: { changes: TurnChange[] }) {
  const [all, setAll] = useState(false);
  const sum = (key: "additions" | "deletions") => changes.reduce((total, change) => total + change[key], 0);
  const listed = all || changes.length <= SHOWN + 1 ? changes : changes.slice(0, SHOWN);
  return (
    <section aria-label="Changed files" className="w-full max-w-xl overflow-hidden rounded-2xl border border-edge text-body">
      <header className="flex h-9 items-center gap-2 border-b border-edge pr-1.5 pl-3.5">
        <span>{changes.length === 1 ? "1 file changed" : `${changes.length} files changed`}</span>
        {changes.length > 1 ? <Counts additions={sum("additions")} deletions={sum("deletions")} /> : null}
        <span className="flex-1" />
        <button type="button" onClick={() => openPanel("review")} className={link}>
          Review
        </button>
        <button type="button" onClick={() => openDiff(null)} className={link}>
          View changes
        </button>
      </header>
      <ul className="py-1">
        {listed.map(({ path, additions, deletions }) => {
          const slash = path.lastIndexOf("/");
          return (
            <li key={path}>
              <button type="button" title={`Show ${path}`} onClick={() => openDiff(path)} className="flex h-7 w-full items-center gap-2 px-3.5 text-left row-hover">
                <span className="shrink-0">{path.slice(slash + 1)}</span>
                <span className="min-w-0 flex-1 truncate text-label text-faint">{path.slice(0, Math.max(0, slash))}</span>
                <Counts additions={additions} deletions={deletions} />
              </button>
            </li>
          );
        })}
      </ul>
      {listed.length < changes.length ? (
        <button type="button" onClick={() => setAll(true)} className="h-8 w-full border-t border-edge px-3.5 text-left text-label text-muted-foreground row-hover hover:text-foreground">
          Show {changes.length - listed.length} more
        </button>
      ) : null}
    </section>
  );
}

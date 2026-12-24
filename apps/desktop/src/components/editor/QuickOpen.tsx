// ⌘P, anywhere in a project: jump to any of its files by typing part of its name or path.

import { useEffect, useRef, useState } from "react";
import { Search } from "lucide-react";
import { Dialog, DialogContent } from "@/components/ui/dialog";
import { cn } from "@/lib/utils";
import { useProjectFiles } from "@/lib/project-files";
import { FileIcon } from "./file-icon";

const LIMIT = 60;

export function QuickOpen({ root, onPick, onClose }: { root: string; onPick: (path: string) => void; onClose: () => void }) {
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);
  const listRef = useRef<HTMLDivElement>(null);

  const files = useProjectFiles(root, query, { limit: LIMIT });
  const results = files ?? [];

  useEffect(() => {
    listRef.current?.querySelector<HTMLElement>(`[data-index="${active}"]`)?.scrollIntoView({ block: "nearest" });
  }, [active]);

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent title="Go to file" size="lg" position="top" hideHeader className="max-h-[62vh]">
        <div className="flex h-12 shrink-0 items-center gap-3 border-b border-edge px-4">
          <Search size={15} strokeWidth={1.7} className="shrink-0 text-muted-foreground" />
          <input
            // biome-ignore lint/a11y/noAutofocus: opened to type in
            autoFocus
            value={query}
            onChange={(e) => {
              setQuery(e.target.value);
              setActive(0);
            }}
            placeholder="Go to file"
            aria-label="Go to file"
            onKeyDown={(e) => {
              if (e.key === "ArrowDown") {
                e.preventDefault();
                setActive((i) => Math.min(results.length - 1, i + 1));
              } else if (e.key === "ArrowUp") {
                e.preventDefault();
                setActive((i) => Math.max(0, i - 1));
              } else if (e.key === "Enter") {
                e.preventDefault();
                const pick = results[active];
                if (pick) onPick(pick);
              }
            }}
            className="w-full bg-transparent text-lead outline-none placeholder:text-faint"
          />
        </div>
        <div ref={listRef} className="min-h-0 overflow-y-auto p-1.5">
          {files === null ? (
            <p className="px-2.5 py-2 text-body text-muted-foreground">Reading the project</p>
          ) : results.length === 0 ? (
            <p className="px-2.5 py-2 text-body text-muted-foreground">No files match.</p>
          ) : (
            results.map((path, index) => {
              const slash = path.lastIndexOf("/");
              return (
                <button
                  key={path}
                  type="button"
                  data-index={index}
                  onMouseEnter={() => setActive(index)}
                  onClick={() => onPick(path)}
                  className={cn(
                    "flex h-8 w-full items-center gap-2.5 rounded-lg px-2.5 text-left",
                    index === active && "bg-selected",
                  )}
                >
                  <FileIcon path={path} className="shrink-0 text-muted-foreground" />
                  <span className="shrink-0 text-body text-foreground">{path.slice(slash + 1)}</span>
                  <span className="min-w-0 truncate text-label text-faint">{slash > 0 ? path.slice(0, slash) : ""}</span>
                </button>
              );
            })
          )}
        </div>
      </DialogContent>
    </Dialog>
  );
}

// The new thread screen above and below the composer: which project this is
// for, and the other ways to begin.

import { homeOf, withoutWorktrees } from "@/lib/kode-worktree-home";
import { ArrowDownToLine, Camera, ChevronDown, FolderPlus, Ghost } from "lucide-react";
import { useState } from "react";
import { IncomingProjectMoves } from "@/components/kode/ProjectMove";
import { ProjectIcon } from "@/components/kode/Logo";
import { SnapshotDialog } from "@/components/kode/SnapshotDialog";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { useAppSettings } from "@/lib/app-settings";
import { openImport } from "@/lib/import-dialog";
import { type KodeProject, useKodeWorkspace } from "@/lib/kode-workspace";
import { isMac } from "@/lib/platform";

export function NewThreadHeading({ project }: { project: KodeProject | null }) {
  const { projects, newChat, importFolder } = useKodeWorkspace();
  return (
    <div className="mb-7 text-center">
      <h1 className="flex flex-wrap items-center justify-center gap-x-1.5 text-2xl tracking-tight">
        {project ? "What should we build in" : "What should we work on"}
        {project ? (
          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <button type="button" title="Choose another project" className="group flex items-center gap-1 rounded-lg font-semibold outline-none">
                <span>{homeOf(project, projects).name}</span>
                <span className="-ml-0.5 font-normal">?</span>
                <ChevronDown size={15} className="text-faint transition-colors group-hover:text-foreground" />
              </button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="center" sideOffset={8} className="max-h-80 w-64 overflow-y-auto">
              {withoutWorktrees(projects).map((item) => (
                <DropdownMenuItem key={item.id} onSelect={() => newChat(item.id)}>
                  <ProjectIcon path={item.path} />
                  <span className="min-w-0 flex-1 truncate">{item.name}</span>
                </DropdownMenuItem>
              ))}
              <DropdownMenuSeparator />
              <DropdownMenuItem onSelect={() => void importFolder()}>
                <FolderPlus size={14} strokeWidth={1.5} />
                Add a folder
              </DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        ) : (
          "?"
        )}
      </h1>
      <button
        type="button"
        onClick={() => (project ? newChat(null) : void importFolder())}
        className="mt-1.5 text-body text-muted-foreground transition-colors hover:text-foreground"
      >
        {project ? "or start without a project" : "or open a folder to work on code"}
      </button>
    </div>
  );
}

const link = "flex h-7 items-center gap-1.5 rounded-lg px-2 text-label text-muted-foreground transition-colors row-hover hover:text-foreground";

export function NewThreadLinks({ project, temporary, onTemporary }: { project: KodeProject | null; temporary: boolean; onTemporary: (on: boolean) => void }) {
  const [snapshot, setSnapshot] = useState(false);
  const { snapshotsEnabled } = useAppSettings();
  return (
    <div className="mt-8 flex flex-col items-center gap-4">
      <div className="flex flex-wrap items-center justify-center gap-1">
        <button type="button" onClick={() => openImport("computer")} title="Carry on from a Claude Code, Codex, Cursor or other session, or from a shared chat" className={link}>
          <ArrowDownToLine size={13} strokeWidth={1.7} />
          Import a session or chat
        </button>
        {isMac && snapshotsEnabled ? (
          <button type="button" onClick={() => setSnapshot(true)} title="Put the screen and what is on it into a new thread" className={link}>
            <Camera size={13} strokeWidth={1.7} />
            Snapshot the screen
          </button>
        ) : null}
        <button
          type="button"
          aria-pressed={temporary}
          onClick={() => onTemporary(!temporary)}
          title="Doesn't use or save memory, and is deleted when you leave it"
          className={`${link} aria-pressed:bg-selected aria-pressed:text-foreground`}
        >
          <Ghost size={13} strokeWidth={1.7} />
          {temporary ? "Temporary thread" : "Make it temporary"}
        </button>
      </div>
      <IncomingProjectMoves />
      {snapshot ? <SnapshotDialog projectId={project?.id ?? null} projectPath={project?.path ?? null} onClose={() => setSnapshot(false)} /> : null}
    </div>
  );
}

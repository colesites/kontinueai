// Under the composer of an open thread: the computer it runs on, its folder
// and the branch that folder is on.

import { Folder, GitBranch, GitFork, Laptop } from "lucide-react";
import { isWorktreePath } from "@/lib/kode-branches";
import { openPanel } from "@/lib/kode-panel";
import { useComputerName } from "@/lib/kode-remote-host";
import { type KodeProject, useKodeWorkspace } from "@/lib/kode-workspace";
import { projectNameOf } from "@/lib/kode-worktree-home";
import { BranchPicker } from "./BranchPicker";
import { useBranches } from "@/lib/git-branches";
import { BarButton } from "./KodeComposerBar";

export function ThreadContextRow({ project }: { project: KodeProject }) {
  const computer = useComputerName();
  const { branches, reload } = useBranches(project.path);
  const { folders } = useKodeWorkspace();
  const worktree = isWorktreePath(project.path);
  const name = projectNameOf(project.id, folders) ?? project.name;
  return (
    <>
      <span title="The agent runs on this computer" className="flex h-7 min-w-0 items-center gap-1.5 px-2 text-label text-muted-foreground @max-[34rem]/composer:hidden">
        <Laptop size={13} strokeWidth={1.7} className="shrink-0" />
        <span className="truncate">{computer}</span>
      </span>
      <BarButton icon={worktree ? <GitFork size={13} strokeWidth={1.7} /> : <Folder size={13} strokeWidth={1.7} />} label={name} title={worktree ? `Worktree at ${project.path}` : project.path} chevron={false} onClick={() => openPanel("files")} />
      {branches?.current ? (
        <BranchPicker root={project.path} repoName={name} onChanged={() => void reload()}>
          <BarButton icon={<GitBranch size={13} strokeWidth={1.7} />} label={branches.current} />
        </BranchPicker>
      ) : null}
    </>
  );
}

// Under the composer when there is no project. Without one the agent can't
// read, change or run anything, so choosing one is a click away.

import { FolderPlus, FolderX } from "lucide-react";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { useKodeWorkspace } from "@/lib/kode-workspace";
import { BarButton } from "./KodeComposerBar";
import { ProjectIcon } from "./Logo";

export function NoProjectBar({ onPick }: { onPick: (projectId: string) => void }) {
  const { projects, importFolder } = useKodeWorkspace();
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <BarButton icon={<FolderX size={13} strokeWidth={1.7} />} label="No project" title="The agent can't read, change or run files without a project" />
      </DropdownMenuTrigger>
      <DropdownMenuContent align="start" side="top" sideOffset={8} className="max-h-80 w-64 overflow-y-auto">
        <p className="px-2.5 pt-1 pb-1.5 text-label text-faint">Work in</p>
        {projects.map((project) => (
          <DropdownMenuItem key={project.id} onSelect={() => onPick(project.id)}>
            <ProjectIcon path={project.path} />
            <span className="min-w-0 flex-1 truncate">{project.name}</span>
          </DropdownMenuItem>
        ))}
        {projects.length ? <DropdownMenuSeparator /> : null}
        <DropdownMenuItem onSelect={() => void importFolder()}>
          <FolderPlus size={14} strokeWidth={1.5} />
          Add a folder
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

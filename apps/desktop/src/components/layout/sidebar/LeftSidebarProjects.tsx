import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { PillButton } from "@/components/settings/settings-ui";
import { Dialog, DialogBody, DialogContent, DialogFooter, fieldClassName } from "@/components/ui/dialog";
import { useAppSettings } from "@/lib/app-settings";
import { useAttention } from "@/lib/kode-attention";
import { useBots } from "@/lib/kode-bots";
import { isSettled } from "@/lib/kode-settled";
import { orderProjects } from "@/lib/kode-project-order";
import { useOpenAgent } from "@/lib/kode-open-agent";
import { useKodeWorkspace, type KodeChat } from "@/lib/kode-workspace";
import { isWorktreePath } from "@/lib/kode-branches";
import { homeOf, withoutWorktrees } from "@/lib/kode-worktree-home";
import { isLegacySubagentFolder, useSubagentLinks, worktreeRepoName } from "@/lib/kode-subagent-links";
import { cn } from "@/lib/utils";
import {
  ArrowRightLeft,
  ChevronRight,
  ChevronsDownUp,
  ChevronsUpDown,
  FolderX,
  MoreHorizontal,
  Pencil,
  Plus,
  SquarePen,
  Trash2,
} from "lucide-react";
import { useMemo, useState } from "react";
import { ProjectIcon } from "@/components/kode/Logo";
import { MoveProjectDialog } from "@/components/kode/ProjectMove";
import SidebarChatRow from "./SidebarChatRow";
import { ProjectStatusRollup } from "./ProjectStatusRollup";

const PAGE_SIZE = 5;
/** The group of threads without a project, in the collapsed list. */
const LOOSE = "";

const sortChats = (a: KodeChat, b: KodeChat) => {
  if (a.pinnedAt !== null || b.pinnedAt !== null) {
    if (a.pinnedAt === null) return 1;
    if (b.pinnedAt === null) return -1;
    if (a.pinnedAt !== b.pinnedAt) return b.pinnedAt - a.pinnedAt;
  }
  return b.updatedAt - a.updatedAt;
};

type ProjectModalProps = {
  initialProject?: { id: string; name: string; description?: string } | null;
  onClose: () => void;
};

/* ── Unified Project Modal for New & Edit project ── */
function ProjectModal({ initialProject, onClose }: ProjectModalProps) {
  const { createProjectRecord, renameProjectRecord } = useKodeWorkspace();
  const [name, setName] = useState(initialProject?.name ?? "");
  const [description, setDescription] = useState(initialProject?.description ?? "");
  const [submitting, setSubmitting] = useState(false);

  const isEditing = Boolean(initialProject);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!name.trim() || submitting) return;

    setSubmitting(true);
    try {
      if (isEditing && initialProject) {
        await renameProjectRecord(initialProject.id, name.trim(), description.trim() || undefined);
      } else {
        await createProjectRecord({
          name: name.trim(),
          description: description.trim() || undefined,
        });
      }
      onClose();
    } catch (err) {
      console.error("[ProjectModal] Failed to save project:", err);
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent
        size="sm"
        title={isEditing ? "Edit project" : "New project"}
        description="Group related chats together in one workspace."
      >
        <form onSubmit={handleSubmit}>
          <DialogBody className="space-y-3.5 pb-4">
            <div>
              <label htmlFor="project-name" className="mb-1 block text-label font-medium">
                Name
              </label>
              <input
                id="project-name"
                type="text"
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder="e.g. Kontinue AI"
                className={fieldClassName("h-9")}
              />
            </div>
            <div>
              <label htmlFor="project-description" className="mb-1 block text-label font-medium">
                Description <span className="font-normal text-muted-foreground">(optional)</span>
              </label>
              <textarea
                id="project-description"
                value={description}
                onChange={(e) => setDescription(e.target.value)}
                placeholder="What is this project about?"
                className={fieldClassName("h-16 resize-none py-2")}
              />
            </div>
          </DialogBody>
          <DialogFooter>
            <PillButton onClick={onClose}>Cancel</PillButton>
            <button
              type="submit"
              disabled={!name.trim() || submitting}
              className="btn-primary flex h-7 items-center rounded-lg px-2.5 text-label font-medium disabled:opacity-40"
            >
              {isEditing ? "Save changes" : "Create project"}
            </button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

/** The first threads of a group, and a way to see the rest. */
function ThreadPage({ chats }: { chats: KodeChat[] }) {
  const [limit, setLimit] = useState(PAGE_SIZE);
  return (
    <>
      {chats.slice(0, limit).map((chat) => (
        <SidebarChatRow key={chat.id} chat={chat} />
      ))}
      {chats.length > limit ? (
        <button
          type="button"
          onClick={() => setLimit((current) => current + PAGE_SIZE * 2)}
          className="h-7 rounded-lg pl-2.5 text-left text-label text-faint transition-colors hover:text-foreground"
        >
          {chats.length - limit} more
        </button>
      ) : null}
    </>
  );
}

const LeftSidebarProjects = () => {
  const { activeTab, activeChatId, projects: unorderedProjects, chats, draftProjectId, importFolder, removeFolder } =
    useKodeWorkspace();
  const { start } = useOpenAgent();
  // Settings → General → Project order.
  const { projectOrder, sidebarGroup } = useAppSettings();
  const attention = useAttention();
  const orderedProjects = useMemo(
    () => orderProjects(unorderedProjects, chats, projectOrder),
    [unorderedProjects, chats, projectOrder],
  );
  const subagents = useSubagentTree(orderedProjects, chats);
  // Worktrees are listed under their project; sub-agents' ones not at all.
  const opened = useMemo(
    () => orderedProjects.filter((project) => !subagents.hiddenProjectIds.has(project.id)),
    [orderedProjects, subagents.hiddenProjectIds],
  );
  const projects = useMemo(() => withoutWorktrees(opened), [opened]);
  const [collapsed, setCollapsed] = useState<Record<string, boolean>>({});
  const [moving, setMoving] = useState<{ name: string; path: string; chatIds: string[] } | null>(null);
  const [projectModalState, setProjectModalState] = useState<{
    open: boolean;
    project?: { id: string; name: string; description?: string } | null;
  }>({ open: false });

  const collapseAll = () =>
    setCollapsed(Object.fromEntries([...projects.map((p) => p.id), LOOSE].map((id) => [id, true])));

  const handleAddProject = () => {
    if (activeTab !== "kode") {
      setProjectModalState({ open: true, project: null });
    } else {
      void importFolder();
    }
  };

  const inKode = activeTab === "kode";
  const botChats = new Set(useBots().map((bot) => bot.chatId));
  const now = Date.now();
  // Older Kode threads are in Settled at the foot of the sidebar.
  const listed = chats
    .filter(
      (chat) =>
        !subagents.subagentChatIds.has(chat.id) &&
        !botChats.has(chat.id) &&
        !(inKode && isSettled(chat, { now, attention: attention(chat.id), activeChatId })),
    )
    .sort(sortChats);
  const loose = listed.filter((chat) => chat.projectId === null);
  const addLabel = inKode ? "Add a project folder" : "New project";
  const allCollapsed = projects.length > 0 && projects.every((project) => collapsed[project.id]);
  const iconButton =
    "grid size-6 shrink-0 place-items-center rounded-md text-muted-foreground transition-colors row-hover hover:text-foreground";

  return (
    <section aria-label="Projects" className="group/projects">
      <div className="flex h-7 items-center justify-between pr-0.5 pl-2.5">
        <h2 className="text-label text-muted-foreground">{inKode && sidebarGroup === "recent" ? "Threads" : "Projects"}</h2>
        <div className="flex items-center gap-0.5">
          {projects.length > 1 ? (
            <button
              type="button"
              onClick={() => (allCollapsed ? setCollapsed({}) : collapseAll())}
              title={allCollapsed ? "Expand all" : "Collapse all"}
              aria-label={allCollapsed ? "Expand all" : "Collapse all"}
              className={cn(iconButton, "opacity-0 group-hover/projects:opacity-100 focus-visible:opacity-100")}
            >
              {allCollapsed ? <ChevronsUpDown size={13} strokeWidth={1.6} /> : <ChevronsDownUp size={13} strokeWidth={1.6} />}
            </button>
          ) : null}
          <button type="button" onClick={handleAddProject} title={addLabel} aria-label={addLabel} className={iconButton}>
            <Plus size={14} strokeWidth={1.6} />
          </button>
        </div>
      </div>

      {projects.length === 0 ? (
        <button
          type="button"
          onClick={handleAddProject}
          className="flex w-full items-start gap-2 rounded-lg px-2.5 py-1.5 text-left text-label leading-relaxed text-muted-foreground transition-colors row-hover hover:text-foreground"
        >
          <span className="grid size-[18px] shrink-0 place-items-center">
            <Plus size={14} strokeWidth={1.6} />
          </span>
          {inKode ? "Add a project folder so agents can read and change its files" : "Group related chats in a project"}
        </button>
      ) : inKode && sidebarGroup === "recent" ? (
        <div className="flex flex-col gap-0.5">
          {listed.map((chat) => (
            <SidebarChatRow key={chat.id} chat={chat} />
          ))}
        </div>
      ) : (
        <div className="flex flex-col gap-2">
          {projects.map((project) => {
            const isCollapsed = collapsed[project.id] ?? false;
            const places = opened.filter((folder) => homeOf(folder, opened) === project).map((folder) => folder.id);
            const isHere = (chat: KodeChat) => chat.projectId !== null && places.includes(chat.projectId);
            const projectChats = listed.filter(isHere);
            const isDraftTarget = draftProjectId !== null && places.includes(draftProjectId);

            return (
              <div key={project.id}>
                <div
                  className={cn(
                    "group/project flex h-8 items-center gap-0.5 rounded-lg pr-1 text-body text-foreground transition-colors row-hover",
                    isDraftTarget && "bg-selected",
                  )}
                >
                  <button
                    type="button"
                    aria-expanded={!isCollapsed}
                    aria-label={isCollapsed ? `Show ${project.name} threads` : `Hide ${project.name} threads`}
                    onClick={() => setCollapsed((current) => ({ ...current, [project.id]: !isCollapsed }))}
                    className="grid h-full shrink-0 place-items-center pl-2.5"
                  >
                    {/* The icon turns into a chevron under the pointer. */}
                    <ProjectIcon path={project.path} className="col-start-1 row-start-1 group-hover/project:invisible" />
                    <ChevronRight
                      size={14}
                      className={cn(
                        "invisible col-start-1 row-start-1 text-muted-foreground transition-transform group-hover/project:visible",
                        !isCollapsed && "rotate-90",
                      )}
                    />
                  </button>
                  <button
                    type="button"
                    // Clicking a project starts a new thread in it (like Claude Code / Codex).
                    onClick={() => start(project.id)}
                    title={inKode && project.path ? project.path : `New chat in ${project.name}`}
                    className="flex h-full min-w-0 flex-1 items-center gap-1.5 pl-2 text-left font-semibold"
                  >
                    <span className="truncate">{project.name}</span>
                    {isCollapsed ? <ProjectStatusRollup chatIds={projectChats.map((chat) => chat.id)} /> : null}
                  </button>
                  <DropdownMenu>
                    <DropdownMenuTrigger asChild>
                      <button
                        type="button"
                        aria-label={`Actions for ${project.name}`}
                        className={cn(iconButton, "hidden group-hover/project:grid data-[state=open]:grid data-[state=open]:text-foreground")}
                      >
                        <MoreHorizontal size={14} strokeWidth={1.6} />
                      </button>
                    </DropdownMenuTrigger>
                    <DropdownMenuContent align="end" sideOffset={4} className="w-52">
                      <DropdownMenuItem onSelect={() => start(project.id)}>
                        <SquarePen />
                        <span>{inKode ? "New thread" : "New chat"}</span>
                      </DropdownMenuItem>
                      <DropdownMenuItem onSelect={() => setProjectModalState({ open: true, project: { id: project.id, name: project.name } })}>
                        <Pencil />
                        <span>{inKode ? "Rename" : "Edit project"}</span>
                      </DropdownMenuItem>
                      {inKode && project.path ? (
                        <DropdownMenuItem
                          onSelect={() => setMoving({ name: project.name, path: project.path, chatIds: chats.filter((chat) => chat.projectId === project.id).map((chat) => chat.id) })}
                        >
                          <ArrowRightLeft />
                          <span>Move to another machine</span>
                        </DropdownMenuItem>
                      ) : null}
                      <DropdownMenuSeparator />
                      <DropdownMenuItem variant="destructive" onSelect={() => places.forEach(removeFolder)}>
                        <Trash2 />
                        <span>{inKode ? "Remove from Kode" : "Remove project"}</span>
                      </DropdownMenuItem>
                    </DropdownMenuContent>
                  </DropdownMenu>
                  <button
                    type="button"
                    onClick={() => start(project.id)}
                    title={inKode ? "New thread" : "New chat"}
                    aria-label={`New ${inKode ? "thread" : "chat"} in ${project.name}`}
                    className={cn(iconButton, "hidden group-hover/project:grid")}
                  >
                    <SquarePen size={13} strokeWidth={1.6} />
                  </button>
                </div>

                {isCollapsed ? null : (
                  <div className={cn("mt-0.5 flex flex-col gap-0.5", !inKode && "pl-[26px]")}>
                    {projectChats.length === 0 ? (
                      <p className={"flex h-7 items-center pl-2.5 text-label text-faint"}>
                        {!inKode ? "No chats yet" : chats.some(isHere) ? "Nothing recent" : "No threads yet"}
                      </p>
                    ) : (
                      <ThreadPage chats={projectChats} />
                    )}
                  </div>
                )}
              </div>
            );
          })}
        </div>
      )}

      {/* Threads whose folder isn't on this computer, or was removed. */}
      {inKode && (projects.length === 0 || sidebarGroup !== "recent") && loose.length > 0 ? (
        <div className="mt-2">
          <button
            type="button"
            aria-expanded={!collapsed[LOOSE]}
            onClick={() => setCollapsed((current) => ({ ...current, [LOOSE]: !current[LOOSE] }))}
            className="group/loose flex h-8 w-full items-center gap-2 rounded-lg px-2.5 text-left text-body font-semibold text-foreground transition-colors row-hover"
          >
            <span className="grid size-[18px] shrink-0 place-items-center text-muted-foreground">
              <FolderX size={14} strokeWidth={1.6} className="group-hover/loose:hidden" />
              <ChevronRight size={14} className={cn("hidden transition-transform group-hover/loose:block", !collapsed[LOOSE] && "rotate-90")} />
            </span>
            No project
          </button>
          {collapsed[LOOSE] ? null : (
            <div className="mt-0.5 flex flex-col gap-0.5">
              <ThreadPage chats={loose} />
            </div>
          )}
        </div>
      ) : null}

      {/* Project Modal for New & Edit project */}
      {projectModalState.open && (
        <ProjectModal
          initialProject={projectModalState.project}
          onClose={() => setProjectModalState({ open: false })}
        />
      )}
      {moving ? (
        <MoveProjectDialog project={moving} chatIds={moving.chatIds} onClose={() => setMoving(null)} />
      ) : null}
    </section>
  );
};

/**
 * Sub-agent runs stay out of the sidebar. Like Claude Code and T3 Code, a
 * session's sub-agents show inside the chat that started them (an expandable
 * row per agent with its steps) and in the panel's Sub-agents section, not as
 * chats of their own; their worktree folders stay out of Projects too. Runs
 * from before links were recorded are recognised by their worktree folders.
 */
function useSubagentTree(projects: { id: string; name: string; path: string }[], chats: KodeChat[]) {
  const links = useSubagentLinks();
  return useMemo(() => {
    const chatIds = new Set(chats.map((chat) => chat.id));
    const projectByPath = new Map(projects.map((project) => [project.path, project]));
    const subagentChatIds = new Set<string>();
    const hiddenProjectIds = new Set<string>();

    for (const [chatId, link] of Object.entries(links)) {
      if (!chatIds.has(chatId)) continue;
      subagentChatIds.add(chatId);
      const folder = projectByPath.get(link.root);
      if (folder && isWorktreePath(folder.path)) hiddenProjectIds.add(folder.id);
    }

    for (const project of projects) {
      if (hiddenProjectIds.has(project.id)) continue;
      const projectChats = chats.filter((chat) => chat.projectId === project.id);
      if (!isLegacySubagentFolder(project.path, projectChats.map((chat) => chat.title))) continue;
      if (!projects.some((p) => p.name === worktreeRepoName(project.path) && !isWorktreePath(p.path))) continue;
      hiddenProjectIds.add(project.id);
      for (const chat of projectChats) subagentChatIds.add(chat.id);
    }

    return { subagentChatIds, hiddenProjectIds };
  }, [links, chats, projects]);
}

export default LeftSidebarProjects;

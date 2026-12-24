import { useState } from "react";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuSub,
  DropdownMenuSubContent,
  DropdownMenuSubTrigger,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { useKodeWorkspace, type KodeChat } from "@/lib/kode-workspace";
import { withoutWorktrees, worktreeLabel } from "@/lib/kode-worktree-home";
import { showBeside, threadTab, updatePanes } from "@/lib/kode-panes";
import { cn } from "@/lib/utils";
import { Archive, Check, Folder, FolderInput, GitBranch, MoreHorizontal, Pencil, Pin, PinOff, Share2, SplitSquareHorizontal, Trash2 } from "lucide-react";
import { ThreadMark } from "@/components/kode/AgentMark";
import { ChatPrLine } from "@/components/kode/PrStatusBar";
import { useActivity, useAttention } from "@/lib/kode-attention";
import { KODE_CHAT_DRAG_TYPE } from "@/components/chat/ChatInput";
import { ShareModal } from "@/components/chat/ShareModal";

/** Compact age: 5m, 3h, 2d, 3w, 4mo, 2y. */
export const formatWhen = (timestamp: number) => {
  const diff = Math.max(0, Date.now() - timestamp);
  const minute = 60_000;
  const hour = 60 * minute;
  const day = 24 * hour;
  const week = 7 * day;
  const month = 30 * day;
  const year = 365 * day;

  if (diff < hour) return `${Math.max(1, Math.floor(diff / minute))}m`;
  if (diff < day) return `${Math.floor(diff / hour)}h`;
  if (diff < week) return `${Math.floor(diff / day)}d`;
  if (diff < month) return `${Math.floor(diff / week)}w`;
  if (diff < year) return `${Math.floor(diff / month)}mo`;
  return `${Math.floor(diff / year)}y`;
};

/** The second line of a thread's card: its agent, and what it is doing. */
function CardLine({ chatId, worktree, attention }: { chatId: string; worktree: string | null; attention: ReturnType<ReturnType<typeof useAttention>> }) {
  const activity = useActivity(chatId);
  return (
    <span className="flex h-[18px] min-w-0 items-center gap-1.5 text-label text-muted-foreground">
      <ThreadMark chatId={chatId} attention={attention} className="-ml-px" />
      {attention === "working" ? (
        <span className="truncate">{activity}</span>
      ) : attention === "needs" ? (
        <span className="truncate text-caution">Needs you</span>
      ) : (
        <>
          <ChatPrLine chatId={chatId} />
          {worktree ? (
            <span title={worktree} className="flex min-w-0 items-center gap-1">
              <GitBranch size={11} strokeWidth={1.75} className="shrink-0" />
              <span className="truncate">{worktree}</span>
            </span>
          ) : null}
        </>
      )}
    </span>
  );
}

const SidebarChatRow = ({ chat }: { chat: KodeChat }) => {
  const {
    activeTab,
    setActiveTab,
    activeChatId,
    selectChat,
    togglePinChat,
    deleteChat,
    renameChat,
    setChatArchived,
    folders,
    assignChatsToFolder,
  } = useKodeWorkspace();
  const inKode = activeTab === "kode";
  const isActive = activeChatId === chat.id;
  const place = folders.find((folder) => folder.id === chat.projectId);
  const isPinned = chat.pinnedAt !== null;
  const attention = useAttention()(chat.id);
  const [isRenaming, setIsRenaming] = useState(false);
  const [title, setTitle] = useState(chat.title);
  const [sharing, setSharing] = useState(false);
  const [menuOpen, setMenuOpen] = useState(false);

  const handleSaveRename = async () => {
    setIsRenaming(false);
    if (title.trim() && title.trim() !== chat.title) {
      await renameChat(chat.id, title.trim());
    } else {
      setTitle(chat.title);
    }
  };

  return (
    <div
      // Kode chats can be dragged into the composer to share their context.
      draggable={inKode && !isRenaming}
      onDragStart={(e) => {
        e.dataTransfer.setData(KODE_CHAT_DRAG_TYPE, JSON.stringify({ id: chat.id, title: chat.title }));
        e.dataTransfer.setData("text/plain", chat.title);
        e.dataTransfer.effectAllowed = "copy";
      }}
      onContextMenu={(event) => {
        event.preventDefault();
        setMenuOpen(true);
      }}
      className={cn(
        "group/chat relative rounded-lg text-body transition-colors",
        inKode ? "min-h-[50px]" : "flex h-8 items-center",
        isActive ? "bg-selected text-foreground" : cn("row-hover hover:text-foreground", inKode ? "" : "text-muted-foreground"),
      )}
    >
      {isRenaming ? (
        <div className={cn("min-w-0 flex-1 px-2", inKode && "py-1.5")}>
          <input
            type="text"
            value={title}
            aria-label="Chat title"
            onChange={(e) => setTitle(e.target.value)}
            onBlur={() => void handleSaveRename()}
            onKeyDown={(e) => {
              if (e.key === "Enter") void handleSaveRename();
              if (e.key === "Escape") {
                setTitle(chat.title);
                setIsRenaming(false);
              }
            }}
            className="h-6 w-full min-w-0 rounded-md border border-ring bg-pane px-1.5 text-body text-foreground outline-none"
            // biome-ignore lint/a11y/noAutofocus: rename was just chosen from the menu
            autoFocus
          />
        </div>
      ) : (
        <button
          type="button"
          aria-current={isActive ? "page" : undefined}
          onClick={() => {
            if (activeTab !== "home" && !inKode) setActiveTab("home");
            selectChat(chat.id);
          }}
          className={cn("w-full min-w-0 flex-1 px-2.5 text-left", inKode ? "flex flex-col gap-1 py-1.5" : "flex h-full items-center")}
        >
          <span className="flex w-full min-w-0 items-center gap-2">
            {/* Bold until you have read what it finished. */}
            <span className={cn("min-w-0 flex-1 truncate", attention === "done" && "font-semibold")}>{chat.title}</span>
            <span className="flex shrink-0 items-center gap-1.5 text-faint group-hover/chat:invisible group-has-[[data-state=open]]/chat:invisible">
              {isPinned ? <Pin size={11} aria-label="Pinned" fill="currentColor" /> : null}
              <span className="tnum text-caption">{formatWhen(chat.updatedAt)}</span>
            </span>
          </span>
          {inKode ? <CardLine chatId={chat.id} worktree={place ? worktreeLabel(place.path) : null} attention={attention} /> : null}
        </button>
      )}

      <DropdownMenu open={menuOpen} onOpenChange={setMenuOpen}>
        <DropdownMenuTrigger asChild>
          <button
            type="button"
            aria-label={`Actions for ${chat.title}`}
            className="absolute top-1.5 right-1.5 hidden size-5 items-center justify-center rounded-md text-muted-foreground transition-colors row-hover hover:text-foreground group-hover/chat:flex focus-visible:flex data-[state=open]:flex data-[state=open]:text-foreground"
          >
            <MoreHorizontal size={14} />
          </button>
        </DropdownMenuTrigger>

        <DropdownMenuContent align="end" sideOffset={4} className="w-48">
          {inKode ? (
            <DropdownMenuItem disabled={isActive} onSelect={() => updatePanes((now) => showBeside(now, threadTab(chat.id), { kind: "thread", chatId: chat.id, kept: true }))}>
              <SplitSquareHorizontal />
              <span>Open to the side</span>
            </DropdownMenuItem>
          ) : null}
          <DropdownMenuItem onSelect={() => void togglePinChat(chat.id, !isPinned)}>
            {isPinned ? <PinOff /> : <Pin />}
            <span>{isPinned ? "Unpin" : "Pin"}</span>
          </DropdownMenuItem>

          <DropdownMenuItem onSelect={() => setIsRenaming(true)}>
            <Pencil />
            <span>Rename</span>
          </DropdownMenuItem>

          {/* Share links are served by the web app, which only has Home chats. */}
          {inKode ? null : (
            <DropdownMenuItem onSelect={() => setSharing(true)}>
              <Share2 />
              <span>Share</span>
            </DropdownMenuItem>
          )}

          {/* Kode threads are filed under local project folders. */}
          {inKode && folders.length > 0 ? (
            <DropdownMenuSub>
              <DropdownMenuSubTrigger>
                <FolderInput />
                <span>Move to project</span>
              </DropdownMenuSubTrigger>
              <DropdownMenuSubContent className="max-h-72 w-52 overflow-y-auto">
                {withoutWorktrees(folders).map((folder) => (
                  <DropdownMenuItem
                    key={folder.id}
                    disabled={folder.id === chat.projectId}
                    onSelect={() => assignChatsToFolder([chat.id], folder.id)}
                  >
                    <Folder />
                    <span className="min-w-0 flex-1 truncate">{folder.name}</span>
                    {folder.id === chat.projectId ? <Check /> : null}
                  </DropdownMenuItem>
                ))}
              </DropdownMenuSubContent>
            </DropdownMenuSub>
          ) : null}

          <DropdownMenuItem onSelect={() => void setChatArchived(chat.id, inKode ? "kode" : "home", true)}>
            <Archive />
            <span>Archive</span>
          </DropdownMenuItem>

          <DropdownMenuSeparator />

          <DropdownMenuItem variant="destructive" onSelect={() => void deleteChat(chat.id)}>
            <Trash2 />
            <span>Delete</span>
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>

      {sharing ? (
        <ShareModal isOpen onClose={() => setSharing(false)} chatId={chat.id} chatTitle={chat.title} />
      ) : null}
    </div>
  );
};

export default SidebarChatRow;

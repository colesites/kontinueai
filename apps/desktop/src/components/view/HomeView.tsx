import { useUser } from "@clerk/clerk-react";
import { AVAILABLE_MODELS, getDefaultModel, type ModelOption } from "@repo/ai/lib/models";
import { useConvexAuth, useConvexConnectionState, useMutation, useQuery } from "convex/react";
import { ArrowDownToLine, ChevronDown, Copy, Pencil, Pin, PinOff, Share, Trash2, X } from "lucide-react";
import { useFollowBottom } from "@/hooks/use-follow-bottom";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Shimmer } from "@/components/ai-elements/shimmer";
import { replaceDraft, setDraft } from "@/lib/kode-drafts";
import { formatElapsed } from "@/lib/kode-attention";
import { ChatInput, type StagedAttachment } from "@/components/chat/ChatInput";
import { ChatMessage } from "@/components/chat/ChatMessage";
import { type ChatTurn, DesktopChatTurnNavigator } from "@/components/chat/DesktopChatTurnNavigator";
import { ResearchRunCard } from "@/components/chat/ResearchInfo";
import { ScrollJumpControls } from "@/components/chat/ScrollJumpControls";
import { ShareModal } from "@/components/chat/ShareModal";
import { ViewHeader } from "@/components/layout/ViewHeader";
import { PillButton } from "@/components/settings/settings-ui";
import { ImportProgress } from "@/components/chat/ImportProgress";
import { importProgressFromTitle } from "@/lib/home-import";
import { openImport } from "@/lib/import-dialog";
import { Dialog, DialogBody, DialogContent, DialogFooter, fieldClassName } from "@/components/ui/dialog";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { useAppSettings } from "@/lib/app-settings";
import { api } from "@/lib/convex-api";
import { attachmentContent } from "@/lib/kode-attachments";
import { type KodeChatMessage, type KodeContentPart, sendKodeChat } from "@/lib/kode-chat";
import { useKodeWorkspace } from "@/lib/kode-workspace";
import { createDeltaBatcher, createRunSlot, useRunSlot } from "@/lib/kode-run-state";
import { useReasoningPreference } from "@/lib/use-reasoning-preference";
import { searchWeb, startResearch, webResearchApi } from "@/lib/web-research";
import { readOfflineValue, writeOfflineValue } from "@/lib/offline-state";

const DESKTOP_MODELS: ModelOption[] = AVAILABLE_MODELS.filter((m) => {
  if (m.modality === "realtime") return false;
  const lower = m.id.toLowerCase();
  return !lower.includes("realtime") && !lower.includes("-live") && !lower.endsWith("/live");
});

function renderMessageContent(content: string | KodeContentPart[] | null): string {
  if (!content) return "";
  if (typeof content === "string") return content;
  return content.map((part) => (part.type === "text" && "text" in part ? part.text : "")).join("\n");
}

const SEARCHING = "Searching the web";

// Home replies in flight, by chat (see kode-run-state.ts).
const homeRunsSlot = createRunSlot<Record<string, { content: string; reasoning?: string; activity?: string }>>({});

export default function HomeView() {
  const { chats, activeChatId, selectChat, createChatRecord, addMessageRecord, togglePinChat, deleteChat, renameChat, openSettings } = useKodeWorkspace();
  const { user } = useUser();

  const [selectedModel, setSelectedModel] = useState<ModelOption>(() => {
    const saved = readOfflineValue(user?.id, "home-model");
    return DESKTOP_MODELS.find((m) => m.id === saved) ?? DESKTOP_MODELS.find((m) => m.isDefault) ?? DESKTOP_MODELS[0] ?? getDefaultModel();
  });
  useEffect(() => {
    writeOfflineValue(user?.id, "home-model", selectedModel.id);
  }, [user?.id, selectedModel.id]);
  const { reasoningEnabled, setReasoningEnabled } = useReasoningPreference();
  // Replies still streaming, by chat. Kept outside the component so leaving
  // Home and coming back still shows them, and a reply never shows up under
  // another chat you switched to.
  const [homeRuns, setHomeRuns] = useRunSlot(homeRunsSlot);
  const inFlightAssistant = activeChatId ? (homeRuns[activeChatId] ?? null) : null;
  const streaming = inFlightAssistant !== null;
  const [streamingElapsed, setStreamingElapsed] = useState(0);
  const streamingTimerRef = useRef<number | null>(null);

  const [shareModalOpen, setShareModalOpen] = useState(false);
  const [renameModalOpen, setRenameModalOpen] = useState(false);
  const [newTitle, setNewTitle] = useState("");
  const renameInputRef = useRef<HTMLInputElement>(null);


  const composerKey = activeChatId ? `home:${activeChatId}` : "home:new";
  const deleteMessagesAfter = useMutation(api.messages.deleteMessagesAfter);
  const createForkedChat = useMutation(api.chats.createChat);

  const activeChat = useMemo(() => {
    return chats.find((c) => c.id === activeChatId) ?? null;
  }, [chats, activeChatId]);
  // A shared-link import still running in this chat (progress is in its title).
  const importing = importProgressFromTitle(activeChat?.title);

  const isHomeChat = Boolean(activeChatId && chats.some((c) => c.id === activeChatId));

  const messagesQuery = useQuery(api.messages.getMessages, isHomeChat && activeChatId ? { chatId: activeChatId } : "skip");
  // Web search stays on until you turn it off. Deep research is for one message.
  const [webSearch, setWebSearch] = useState(false);
  const [deepResearch, setDeepResearch] = useState(false);
  const [startingResearch, setStartingResearch] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const researchUsage = useQuery(webResearchApi.webResearch.getUsage, {});
  const researchRun = useQuery(webResearchApi.webResearchRuns.forChat, isHomeChat && activeChatId ? { chatId: activeChatId } : "skip");
  const { isAuthenticated } = useConvexAuth();
  const { isWebSocketConnected } = useConvexConnectionState();
  const [lastMessages, setLastMessages] = useState<{ chatId: string; messages: NonNullable<typeof messagesQuery> } | null>(null);
  useEffect(() => {
    if (messagesQuery && activeChatId && isAuthenticated && isWebSocketConnected) {
      setLastMessages({ chatId: activeChatId, messages: messagesQuery });
    }
  }, [messagesQuery, activeChatId, isAuthenticated, isWebSocketConnected]);
  const dbMessages = (isAuthenticated && isWebSocketConnected ? messagesQuery : undefined) ??
    (lastMessages?.chatId === activeChatId ? lastMessages.messages : undefined);

  const displayMessages = useMemo(() => {
    const db = (dbMessages ?? []).map((m) => ({
      id: m._id as string | undefined,
      role: m.role as "user" | "assistant" | "system",
      content: m.content,
      createdAt: m.createdAt as number | undefined,
      reasoning: undefined as string | undefined,
      research: m.metadata?.sources?.length ? { kind: m.metadata.research ?? ("search" as const), sources: m.metadata.sources } : undefined,
    }));
    if (inFlightAssistant) {
      return [
        ...db,
        {
          id: undefined,
          role: "assistant" as const,
          content: inFlightAssistant.content,
          createdAt: undefined,
          reasoning: inFlightAssistant.reasoning,
          research: undefined,
        },
      ];
    }
    return db;
  }, [dbMessages, inFlightAssistant]);

  // Compute user turns for DesktopChatTurnNavigator
  const turns = useMemo<ChatTurn[]>(() => {
    const result: ChatTurn[] = [];
    displayMessages.forEach((msg, idx) => {
      if (msg.role === "user") {
        const text = renderMessageContent(msg.content).replace(/\s+/g, " ").trim();
        const preview = text.length > 46 ? `${text.slice(0, 46).trimEnd()}...` : text || `Prompt ${result.length + 1}`;
        result.push({ id: `turn-${idx}`, preview });
      }
    });
    return result;
  }, [displayMessages]);

  // Sending adds a turn, which brings the chat back to its end.
  const follow = useFollowBottom(activeChatId, turns.length);
  const { scroller, stop: stopFollowing } = follow;
  const getScrollElement = useCallback(() => scroller, [scroller]);
  const { showTurnNavigator } = useAppSettings();

  const handleJumpToTurn = useCallback((turnId: string) => {
    const el = document.getElementById(turnId);
    if (el) {
      stopFollowing();
      el.scrollIntoView({ behavior: "smooth", block: "start" });
    }
  }, [stopFollowing]);

  useEffect(() => {
    if (renameModalOpen) renameInputRef.current?.focus();
  }, [renameModalOpen]);

  useEffect(() => {
    if (streaming) {
      setStreamingElapsed(1);
      const start = Date.now();
      streamingTimerRef.current = window.setInterval(() => {
        setStreamingElapsed(Math.max(1, Math.floor((Date.now() - start) / 1000)));
      }, 1000);
    } else {
      if (streamingTimerRef.current) {
        clearInterval(streamingTimerRef.current);
        streamingTimerRef.current = null;
      }
      setStreamingElapsed(0);
    }
    return () => {
      if (streamingTimerRef.current) {
        clearInterval(streamingTimerRef.current);
        streamingTimerRef.current = null;
      }
    };
  }, [streaming]);

  const isPinned = activeChat ? activeChat.pinnedAt !== null : false;

  const handleTogglePin = async () => {
    if (activeChatId) {
      await togglePinChat(activeChatId, !isPinned);
    }
  };

  const handleDeleteChat = async () => {
    if (activeChatId) {
      await deleteChat(activeChatId);
    }
  };

  const handleCopyMarkdown = () => {
    const md = displayMessages
      .map((m) => {
        const role = m.role === "user" ? "**User**" : "**Assistant**";
        const content = renderMessageContent(m.content);
        return `${role}:\n${content}\n`;
      })
      .join("\n---\n\n");
    void navigator.clipboard.writeText(md);
  };

  const handleSend = async (text: string, _modelId?: string, attachments?: StagedAttachment[], webSearchEnabled?: boolean, sendReasoningEnabled?: boolean, historyOverride?: KodeChatMessage[]) => {
    const promptText = text.trim();
    if (!promptText || streaming) return;
    setNotice(null);
    if (deepResearch && !historyOverride) return await handleResearch(promptText, attachments);

    let chatId = activeChatId;
    if (!chatId) {
      chatId = await createChatRecord({ title: promptText.slice(0, 50) });
      selectChat(chatId);
    }

    // Attachments: images go to the model as images, text files inline.
    const { content: userContent, note } = attachmentContent(promptText, attachments ?? []);
    const userMsg: KodeChatMessage = { role: "user", content: userContent };
    // Message payload sent to backend: prior messages in display plus new user prompt
    const messagesPayload: KodeChatMessage[] = [...(historyOverride ?? displayMessages), userMsg];

    const runChatId = chatId;
    const setRun = (next: { content: string; reasoning?: string; activity?: string } | null) =>
      setHomeRuns((current) => {
        const copy = { ...current };
        if (next) copy[runChatId] = next;
        else delete copy[runChatId];
        return copy;
      });
    setRun({ content: "", reasoning: "", activity: webSearchEnabled ? SEARCHING : undefined });
    // Without Web search on, most messages need no search, so only say so
    // once it is taking a moment.
    const slowSearch = webSearchEnabled ? undefined : window.setTimeout(() => setRun({ content: "", reasoning: "", activity: SEARCHING }), 900);

    let assistantContent = "";
    let assistantReasoning = "";
    // Redraw at most every 50ms while streaming, not once per token.
    const redraw = createDeltaBatcher<"reply">(() =>
      setRun({ content: assistantContent, reasoning: assistantReasoning }),
    );
    try {
      const [web] = await Promise.all([
        searchWeb(promptText, webSearchEnabled ? "forced" : "auto", runChatId).catch((error: unknown) => {
          // A search nobody asked for can fail quietly; the answer still comes.
          if (webSearchEnabled) setNotice(`Answered without the web. ${error instanceof Error ? error.message : String(error)}`);
          return null;
        }),
        addMessageRecord({
          chatId,
          role: "user",
          content: note ? `${promptText}\n\n${note}` : promptText,
          model: selectedModel.id,
        }),
      ]);
      window.clearTimeout(slowSearch);
      setRun({ content: "", reasoning: "" });

      const reply = await sendKodeChat({
        // Through the Kontinue server: plan access + monthly request quota.
        kontinueServer: true,
        surface: "home",
        messages: messagesPayload,
        systemContext: web?.context,
        modelId: selectedModel.id,
        reasoningEnabled: sendReasoningEnabled ?? reasoningEnabled,
        onEvent: (evt) => {
          if (evt.type === "content") {
            assistantContent += evt.delta;
            redraw.push("reply", evt.delta);
          } else if (evt.type === "reasoning") {
            assistantReasoning += evt.delta;
            redraw.push("reply", evt.delta);
          }
        },
      });

      // A reply that stopped early says so instead of ending mid-sentence.
      const finalText = reply.truncated
        ? `${assistantContent.trim()}\n\n> The reply was cut off before it finished. Ask me to continue.`
        : assistantContent;
      await addMessageRecord({
        chatId,
        role: "assistant",
        content: finalText.trim() ? finalText : reply.content,
        model: selectedModel.id,
        ...(web?.sources.length ? { sources: web.sources, research: web.kind } : {}),
      });
    } catch (err) {
      console.error("[HomeView] Error sending message:", err);
      const errorMsg = err instanceof Error ? err.message : String(err);
      // Keep what had already arrived above the error.
      const partial = assistantContent.trim();
      try {
        await addMessageRecord({
          chatId,
          role: "assistant",
          content: `${partial ? `${partial}\n\n` : ""}> Couldn't finish the reply from ${selectedModel.name}: ${errorMsg}`,
          model: selectedModel.id,
        });
      } catch {
        // Offline: nothing more can be saved.
      }
    } finally {
      window.clearTimeout(slowSearch);
      redraw.flush();
      setRun(null);
    }
  };

  /** The server adds the question to the chat, and later the report. */
  const handleResearch = async (question: string, attachments?: StagedAttachment[]) => {
    if (attachments?.length) {
      setDraft(composerKey, question, attachments);
      replaceDraft(composerKey, question);
      setNotice("Deep research can't read attachments. Remove them, or turn it off.");
      return;
    }
    let created: string | null = null;
    try {
      const chatId = activeChatId ?? (created = await createChatRecord({ title: question.slice(0, 50) }));
      setStartingResearch(true);
      await startResearch(question, chatId);
      setDeepResearch(false);
      if (created) selectChat(created);
    } catch (error) {
      if (created) await deleteChat(created, "home", { confirm: false }).catch(() => {});
      replaceDraft(composerKey, question);
      setNotice(error instanceof Error ? error.message : String(error));
    } finally {
      setStartingResearch(false);
    }
  };

  const handleRetry = async (msgIndex?: number) => {
    if (streaming) return;
    let targetUserMsg = "";
    const list = displayMessages.slice(0, msgIndex !== undefined ? msgIndex : displayMessages.length);
    for (let i = list.length - 1; i >= 0; i--) {
      if (list[i].role === "user") {
        targetUserMsg = renderMessageContent(list[i].content);
        break;
      }
    }
    if (targetUserMsg) {
      await handleSend(targetUserMsg);
    }
  };

  const handleEdit = async (msgIndex: number, newContent: string, messageId?: string) => {
    if (streaming || !newContent.trim()) return;
    const history = displayMessages.slice(0, msgIndex).map((message) => ({
      role: message.role,
      content: message.content,
    }));
    if (messageId) {
      await deleteMessagesAfter({ messageId, inclusive: true });
    }
    await handleSend(newContent.trim(), undefined, undefined, undefined, undefined, history);
  };

  const handleRewind = async (messageId: string, text: string) => {
    replaceDraft(composerKey, text);
    await deleteMessagesAfter({ messageId, inclusive: true });
  };

  const handleFork = async (msgIndex: number) => {
    const slice = (dbMessages ?? []).slice(0, msgIndex + 1);
    if (slice.length === 0) return;
    const chatId = await createForkedChat({
      title: `${activeChat?.title ?? "Chat"} fork`,
      provider: "manual",
      importMethod: "manual",
      messages: slice.map((message) => ({
        role: message.role,
        content: message.content,
      })),
    });
    selectChat(chatId);
  };

  const reports = researchUsage?.capabilities.find((item) => item.id === "agent");
  const toggleResearch = () => {
    setNotice(null);
    if (!deepResearch && !reports?.remaining) {
      setNotice(reports?.included ? "You've used this month's deep research reports." : "Deep research isn't in your plan. Upgrade to use it.");
      return;
    }
    setDeepResearch(!deepResearch);
    setWebSearch(false);
  };

  const isChatActive = Boolean(activeChatId) || displayMessages.length > 0;

  const composer = (
    <>
    {notice ? (
      <div role="alert" className="mb-2 flex items-center gap-2 px-2 text-label text-muted-foreground">
        <span className="min-w-0 flex-1">{notice}</span>
        <button type="button" aria-label="Dismiss" onClick={() => setNotice(null)} className="grid size-5 place-items-center rounded-md row-hover">
          <X size={12} />
        </button>
      </div>
    ) : null}
    <ChatInput
        draftKey={composerKey}
        loading={streaming || startingResearch}
        webSearchEnabled={webSearch}
        onWebSearchToggle={(on) => {
          setWebSearch(on);
          if (on) setDeepResearch(false);
        }}
        deepResearch={
          researchUsage?.configured && reports && !reports.disabled
            ? { enabled: deepResearch, note: reports.included ? `${reports.remaining} left` : "Upgrade", onToggle: toggleResearch }
            : undefined
        }
        compact={isChatActive}
          placeholder="Ask anything"
        hideAgentMode
        models={DESKTOP_MODELS}
        modelId={selectedModel.id}
        onModelChange={(newId) => {
          const found = DESKTOP_MODELS.find((m) => m.id === newId);
          if (found) setSelectedModel(found);
        }}
        onOpenConnectors={() => openSettings("integrations")}
        reasoningEnabled={reasoningEnabled}
        onReasoningToggle={setReasoningEnabled}
        onSend={(text, _m, atts, w, r) => void handleSend(text, selectedModel.id, atts, w, r)}
      />
    </>
  );

  return (
    <div className="relative flex min-h-0 w-full flex-1 flex-col overflow-hidden">
      {/* Floating Desktop Chat Turn Navigator on the Right Side */}
      {isChatActive && showTurnNavigator && <DesktopChatTurnNavigator turns={turns} getScrollElement={getScrollElement} onJumpToTurn={handleJumpToTurn} />}

      {/* Active Conversation View */}
      {isChatActive ? (
        <div className="relative flex flex-1 flex-col overflow-hidden">
          <ViewHeader className="justify-between">
            <DropdownMenu>
              <DropdownMenuTrigger asChild>
                <button type="button" className="flex h-7 min-w-0 items-center gap-1.5 rounded-lg px-2 text-body font-medium row-hover data-[state=open]:bg-selected">
                  <span className="max-w-[420px] truncate">{activeChat?.title || (displayMessages[0] ? renderMessageContent(displayMessages[0].content).slice(0, 45) : "Chat")}</span>
                  <ChevronDown size={12} className="shrink-0 text-faint" />
                </button>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="start" sideOffset={6} className="w-52">
                <DropdownMenuItem
                  onSelect={() => {
                    setNewTitle(activeChat?.title || "");
                    setRenameModalOpen(true);
                  }}
                >
                  <Pencil size={14} strokeWidth={1.5} />
                  <span>Rename</span>
                </DropdownMenuItem>
                <DropdownMenuItem onSelect={() => void handleTogglePin()}>
                  {isPinned ? (
                    <>
                      <PinOff size={14} strokeWidth={1.5} />
                      <span>Unpin</span>
                    </>
                  ) : (
                    <>
                      <Pin size={14} strokeWidth={1.5} />
                      <span>Pin</span>
                    </>
                  )}
                </DropdownMenuItem>
                <DropdownMenuItem onSelect={handleCopyMarkdown}>
                  <Copy size={14} strokeWidth={1.5} />
                  <span>Copy Markdown</span>
                </DropdownMenuItem>
                <DropdownMenuSeparator />
                <DropdownMenuItem variant="destructive" onSelect={() => void handleDeleteChat()}>
                  <Trash2 size={14} strokeWidth={1.5} />
                  <span>Delete</span>
                </DropdownMenuItem>
              </DropdownMenuContent>
            </DropdownMenu>

            <button type="button" onClick={() => setShareModalOpen(true)} title="Share chat" aria-label="Share chat" className="grid size-7 place-items-center rounded-lg text-muted-foreground row-hover hover:text-foreground">
              <Share size={14} strokeWidth={1.7} />
            </button>
          </ViewHeader>

          {/* Scrollable Messages Stream (Same max-w-3xl width as ChatInput) */}
          <div ref={follow.scrollerRef} className="min-h-0 flex-1 overflow-y-auto pt-2 pb-4">
            <div ref={follow.contentRef} className="flex flex-col gap-4 px-4 pt-4 pb-6 max-w-3xl mx-auto w-full">
              {importing && displayMessages.length === 0 ? <ImportProgress {...importing} /> : null}
              {displayMessages.map((msg, i) => {
                const textContent = renderMessageContent(msg.content);
                const isUser = msg.role === "user";
                const imageParts = Array.isArray(msg.content)
                  ? (msg.content as KodeContentPart[])
                      .filter((p) => p.type === "image_url")
                      .map(
                        (p) =>
                          (
                            p as {
                              type: "image_url";
                              image_url: { url: string };
                            }
                          ).image_url.url,
                      )
                  : undefined;

                return (
                  <div key={msg.id ?? "live-reply"} id={`turn-${i}`}>
                    <ChatMessage
                      role={msg.role as "user" | "assistant" | "system"}
                      content={textContent}
                      reasoning={msg.reasoning}
                      createdAt={msg.createdAt}
                      images={imageParts}
                      research={msg.research}
                      isStreaming={streaming && i === displayMessages.length - 1 && !isUser}
                      onRetry={() => void handleRetry(i)}
                      onEdit={isUser ? (newContent) => void handleEdit(i, newContent, msg.id) : undefined}
                      onFork={() => void handleFork(i)}
                      onRewind={
                        isUser && msg.id
                          ? () => {
                              const messageId = msg.id;
                              if (messageId) void handleRewind(messageId, textContent);
                            }
                          : undefined
                      }
                    />
                  </div>
                );
              })}

              {streaming ? <Shimmer className="text-body">{inFlightAssistant?.activity ?? `Working for ${formatElapsed(streamingElapsed * 1000)}`}</Shimmer> : null}
              {researchRun && !streaming ? <ResearchRunCard key={researchRun._id} run={researchRun} onRetry={() => startResearch(researchRun.query, activeChatId as string)} /> : null}
            </div>
          </div>

          {/* Bottom Chat Input Bar (Same max-w-3xl width as messages) */}
          <div className="relative z-20 shrink-0 px-6 pb-4">
            <ScrollJumpControls className="-top-5" showTop={follow.awayFromTop} showLatest={!follow.atBottom} onTop={follow.toTop} onLatest={follow.toBottom} />

            <div className="max-w-3xl mx-auto">
              {composer}
            </div>
          </div>
        </div>
      ) : (
        <>
          <div data-tauri-drag-region className="h-10 shrink-0" />
          <div className="flex min-h-0 flex-1 flex-col justify-center overflow-y-auto px-6 pb-16">
            <div className="mx-auto w-full max-w-3xl">
              <h1 className="mb-7 text-center text-2xl tracking-tight">What do you want to know?</h1>
              {composer}
              <div className="mt-6 flex justify-center">
                <button type="button" onClick={() => openImport("link")} className="flex h-7 items-center gap-1.5 rounded-lg px-2 text-label text-muted-foreground transition-colors row-hover hover:text-foreground">
                  <ArrowDownToLine size={13} strokeWidth={1.7} />
                  Import a chat from ChatGPT, Claude or Gemini
                </button>
              </div>
            </div>
          </div>
        </>
      )}

      {/* Modals */}
      <ShareModal isOpen={shareModalOpen} onClose={() => setShareModalOpen(false)} chatId={activeChatId || ""} chatTitle={activeChat?.title || "Conversation"} />

      <Dialog open={renameModalOpen} onOpenChange={setRenameModalOpen}>
        <DialogContent title="Rename conversation" size="sm">
          <form
            onSubmit={(event) => {
              event.preventDefault();
              if (activeChatId && newTitle.trim()) {
                void renameChat(activeChatId, newTitle.trim());
                setRenameModalOpen(false);
              }
            }}
          >
            <DialogBody className="pb-4">
              <input
                type="text"
                value={newTitle}
                onChange={(e) => setNewTitle(e.target.value)}
                ref={renameInputRef}
                aria-label="Conversation title"
                placeholder="Conversation title"
                className={fieldClassName("h-9")}
              />
            </DialogBody>
            <DialogFooter>
              <PillButton onClick={() => setRenameModalOpen(false)}>Cancel</PillButton>
              <button
                type="submit"
                disabled={!newTitle.trim()}
                className="btn-primary flex h-8 items-center rounded-lg px-3 text-label font-medium disabled:opacity-40"
              >
                Save
              </button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>
    </div>
  );
}

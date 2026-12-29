import { ExpandableImage } from "@/components/ui/image-viewer";
import { type ReactNode, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ChainOfThought, ChainOfThoughtContent, ChainOfThoughtHeader } from "@/components/ai-elements/chain-of-thought";
import { MessageResponse } from "@/components/ai-elements/message";
import { Shimmer } from "@/components/ai-elements/shimmer";
import { ResearchSources } from "@/components/chat/ResearchInfo";
import { CollapsibleUserText } from "@/components/chat/CollapsibleUserText";
import { CopyIcon, EditIcon, ForkIcon, RewindIcon, SpeakIcon } from "@/components/chat/message-action-icons";
import { LinkedText } from "@/components/ui/text-link";
import type { ResearchKind, WebSource } from "@repo/core/web-research";
import { cn } from "@/lib/utils";

function useTextToSpeech(content: string) {
  const [isSpeaking, setIsSpeaking] = useState(false);

  const speechText = useMemo(() => {
    if (!content) return "";
    return content
      .replace(/```[\s\S]*?```/g, " ")
      .replace(/`([^`]+)`/g, "$1")
      .replace(/\[(.*?)\]\((.*?)\)/g, "$1")
      .replace(/#+\s/g, "")
      .replace(/\s{2,}/g, " ")
      .trim();
  }, [content]);

  useEffect(() => {
    return () => {
      if (typeof window !== "undefined" && window.speechSynthesis) {
        window.speechSynthesis.cancel();
      }
    };
  }, []);

  const handleSpeak = useCallback(() => {
    if (typeof window === "undefined" || !speechText || !window.speechSynthesis) return;
    const synth = window.speechSynthesis;
    if (synth.speaking || synth.pending) {
      synth.cancel();
      setIsSpeaking(false);
      return;
    }
    const utterance = new SpeechSynthesisUtterance(speechText);
    utterance.onend = () => setIsSpeaking(false);
    utterance.onerror = () => setIsSpeaking(false);
    setIsSpeaking(true);
    synth.speak(utterance);
  }, [speechText]);

  return { isSpeaking, speechText, handleSpeak };
}

function IconButton({ title, onClick, disabled, children }: { title: string; onClick: () => void; disabled?: boolean; children: ReactNode }) {
  return (
    <button
      type="button"
      title={title}
      aria-label={title}
      disabled={disabled}
      onClick={onClick}
      className="flex size-6 items-center justify-center rounded-md text-faint transition-colors row-hover hover:text-foreground disabled:cursor-not-allowed disabled:opacity-30"
    >
      {children}
    </button>
  );
}

function formatMessageStamp(timestamp?: number): string {
  if (!timestamp) return "";
  const date = new Date(timestamp);
  const time = date.toLocaleTimeString([], {
    hour: "numeric",
    minute: "2-digit",
  });
  const startOfDay = (value: Date) => new Date(value.getFullYear(), value.getMonth(), value.getDate()).getTime();
  const dayDiff = Math.round((startOfDay(new Date()) - startOfDay(date)) / 86_400_000);
  if (dayDiff <= 0) return time;
  if (dayDiff === 1) return `Yesterday, ${time}`;
  if (dayDiff < 7) {
    return `${date.toLocaleDateString([], { weekday: "short" })}, ${time}`;
  }
  return `${date.toLocaleDateString([], { month: "short", day: "numeric" })}, ${time}`;
}

export interface ChatMessageProps {
  role: "user" | "assistant" | "system";
  content: string;
  reasoning?: string;
  isStreaming?: boolean;
  onRetry?: () => void;
  onEdit?: (newContent: string) => void;
  onFork?: () => void;
  onRewind?: () => void;
  createdAt?: number;
  images?: string[];
  /** Set when the web was searched for this answer. */
  research?: { kind: ResearchKind; sources: WebSource[] };
}

export function ChatMessage({ role, content, reasoning, isStreaming, onEdit, onFork, onRewind, createdAt, images, research }: ChatMessageProps) {
  const [isEditing, setIsEditing] = useState(false);
  const [draft, setDraft] = useState(content);
  const [copied, setCopied] = useState(false);
  const [thinkingSeconds, setThinkingSeconds] = useState(0);
  const timerRef = useRef<number | null>(null);
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const { isSpeaking, speechText, handleSpeak } = useTextToSpeech(content);

  const isUser = role === "user";
  const timeStr = formatMessageStamp(createdAt);

  useEffect(() => {
    if (isStreaming && reasoning && !content) {
      if (!timerRef.current) {
        const start = Date.now();
        setThinkingSeconds(1);
        timerRef.current = window.setInterval(() => {
          setThinkingSeconds(Math.max(1, Math.floor((Date.now() - start) / 1000)));
        }, 1000);
      }
    } else {
      if (timerRef.current) {
        clearInterval(timerRef.current);
        timerRef.current = null;
      }
    }
    return () => {
      if (timerRef.current) {
        clearInterval(timerRef.current);
        timerRef.current = null;
      }
    };
  }, [isStreaming, reasoning, content]);

  const handleCopy = () => {
    void navigator.clipboard.writeText(content);
    setCopied(true);
    setTimeout(() => setCopied(false), 2000);
  };

  const startEdit = () => {
    setDraft(content);
    setIsEditing(true);
  };

  const cancelEdit = () => setIsEditing(false);

  const saveEdit = () => {
    const next = draft.trim();
    if (!next || next === content.trim()) {
      setIsEditing(false);
      return;
    }
    onEdit?.(next);
    setIsEditing(false);
  };

  useEffect(() => {
    if (!isEditing) return;
    const el = textareaRef.current;
    if (!el) return;
    el.focus();
    el.setSelectionRange(el.value.length, el.value.length);
    el.style.height = "auto";
    el.style.height = `${el.scrollHeight}px`;
  }, [isEditing]);

  if (role === "system") return null;

  return (
    <div className={cn("py-2.5", isUser ? "flex justify-end" : "flex justify-start")}>
      <div className={cn("group max-w-[92%] sm:max-w-[85%]", isUser ? "ml-auto w-fit" : "w-full max-w-full")}>
        {isUser ? (
          <div className="flex flex-col items-end gap-1.5">
            {images && images.length > 0 && (
              <div className="flex flex-wrap justify-end gap-2 mb-1">
                {images.map((src) => (
                  <div key={src} className="overflow-hidden rounded-xl border border-edge">
                    <ExpandableImage src={src} alt="Attachment" wrapperClassName="block" className="max-h-40 max-w-64 object-cover" />
                  </div>
                ))}
              </div>
            )}

            {isEditing && onEdit ? (
              <div className="user-bubble w-full min-w-[280px] p-3 sm:min-w-[420px]">
                <textarea
                  ref={textareaRef}
                  value={draft}
                  aria-label="Edit message"
                  onChange={(e) => {
                    setDraft(e.target.value);
                    const el = e.currentTarget;
                    el.style.height = "auto";
                    el.style.height = `${el.scrollHeight}px`;
                  }}
                  onKeyDown={(e) => {
                    if (e.key === "Escape") {
                      e.preventDefault();
                      cancelEdit();
                    } else if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
                      e.preventDefault();
                      saveEdit();
                    }
                  }}
                  rows={1}
                  className="w-full resize-none bg-transparent px-1 text-lead leading-relaxed outline-none"
                />
                <div className="flex items-center justify-end gap-1.5 pt-1.5">
                  <button type="button" onClick={cancelEdit} className="h-7 rounded-lg px-2.5 text-label text-muted-foreground row-hover hover:text-foreground">
                    Cancel
                  </button>
                  <button type="button" onClick={saveEdit} disabled={!draft.trim() || draft.trim() === content.trim()} className="btn-primary h-7 rounded-lg px-3 text-label font-medium disabled:opacity-40">
                    Send
                  </button>
                </div>
              </div>
            ) : (
              <div className="user-bubble px-4 py-2.5 text-lead leading-relaxed">
                <CollapsibleUserText>
                  <div className="whitespace-pre-wrap [overflow-wrap:anywhere]"><LinkedText>{content}</LinkedText></div>
                </CollapsibleUserText>
              </div>
            )}

            {!isEditing && (
              <div className="msg-actions flex items-center gap-0.5 pr-1 text-caption text-faint transition-opacity">
                {timeStr ? <span>{timeStr}</span> : null}
                <IconButton title="Copy" onClick={handleCopy}>
                  <CopyIcon copied={copied} />
                </IconButton>
                {onRewind ? (
                  <IconButton title="Rewind to here" onClick={onRewind}>
                    <RewindIcon />
                  </IconButton>
                ) : null}
                {onFork ? (
                  <IconButton title="Fork from here" onClick={onFork}>
                    <ForkIcon />
                  </IconButton>
                ) : null}
                {onEdit ? (
                  <IconButton title="Edit" onClick={startEdit}>
                    <EditIcon />
                  </IconButton>
                ) : null}
              </div>
            )}
          </div>
        ) : (
          <div className="w-full py-1 text-foreground">
            {reasoning ? (
              <ChainOfThought className="mb-3">
                <ChainOfThoughtHeader>{isStreaming && !content ? <Shimmer>Thinking</Shimmer> : thinkingSeconds > 0 ? `Thought for ${thinkingSeconds}s` : "Thought"}</ChainOfThoughtHeader>
                <ChainOfThoughtContent className="mt-2 border-l border-edge pl-4 text-body leading-relaxed whitespace-pre-wrap text-muted-foreground">{reasoning}</ChainOfThoughtContent>
              </ChainOfThought>
            ) : null}

            <div className="prose max-w-none break-words text-foreground dark:prose-invert text-lead leading-relaxed">
              <MessageResponse>{content}</MessageResponse>
            </div>
            {research ? <ResearchSources {...research} /> : null}

            {!isStreaming && (
              <div className="msg-actions mt-0.5 -ml-1 flex items-center gap-0.5 text-faint transition-opacity">
                <IconButton title="Copy" onClick={handleCopy}>
                  <CopyIcon copied={copied} />
                </IconButton>
                {onFork ? (
                  <IconButton title="Fork from here" onClick={onFork}>
                    <ForkIcon />
                  </IconButton>
                ) : null}
                <IconButton title={isSpeaking ? "Stop reading" : "Read aloud"} onClick={handleSpeak} disabled={!speechText}>
                  <SpeakIcon speaking={isSpeaking} />
                </IconButton>
                {timeStr ? <span className="px-1 text-caption">{timeStr}</span> : null}
              </div>
            )}
          </div>
        )}
      </div>
    </div>
  );
}

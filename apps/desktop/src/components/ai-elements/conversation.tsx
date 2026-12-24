"use client";

import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";
import type { UIMessage } from "ai";
import { DownloadIcon } from "lucide-react";
import type { ComponentProps, CSSProperties } from "react";
import { createPortal } from "react-dom";
import { createContext, useCallback, useContext } from "react";
import { ScrollJumpControls } from "@/components/chat/ScrollJumpControls";
import { type FollowBottom, useFollowBottom } from "@/hooks/use-follow-bottom";

const ConversationContext = createContext<FollowBottom | null>(null);

/** The conversation's scrolling, for controls inside <Conversation>. */
export function useConversation(): FollowBottom {
  const context = useContext(ConversationContext);
  if (!context) throw new Error("useConversation must be used within <Conversation>");
  return context;
}

export type ConversationProps = ComponentProps<"div"> & {
  /** The chat shown; opening another starts at its end. */
  chat: string | null;
  /** Changes with each message you send. */
  lastSent?: string | number | null;
};

export const Conversation = ({ className, chat, lastSent, ...props }: ConversationProps) => {
  const follow = useFollowBottom(chat, lastSent);
  return (
    <ConversationContext.Provider value={follow}>
      <div className={cn("relative flex-1 overflow-y-hidden", className)} role="log" {...props} />
    </ConversationContext.Provider>
  );
};

export type ConversationContentProps = ComponentProps<"div">;

export const ConversationContent = ({ className, ...props }: ConversationContentProps) => {
  const { scrollerRef, contentRef } = useConversation();
  return (
    <div ref={scrollerRef} className="h-full w-full overflow-y-auto overflow-x-hidden [scrollbar-gutter:stable_both-edges]">
      <div ref={contentRef} className={cn("flex flex-col gap-8 p-4", className)} {...props} />
    </div>
  );
};

export type ConversationEmptyStateProps = ComponentProps<"div"> & {
  title?: string;
  description?: string;
  icon?: React.ReactNode;
};

export const ConversationEmptyState = ({
  className,
  title = "No messages yet",
  description = "Start a conversation to see messages here",
  icon,
  children,
  ...props
}: ConversationEmptyStateProps) => (
  <div
    className={cn(
      "flex size-full flex-col items-center justify-center gap-3 p-8 text-center",
      className
    )}
    {...props}
  >
    {children ?? (
      <>
        {icon && <div className="text-muted-foreground">{icon}</div>}
        <div className="space-y-1">
          <h3 className="font-medium text-sm">{title}</h3>
          {description && (
            <p className="text-muted-foreground text-sm">{description}</p>
          )}
        </div>
      </>
    )}
  </div>
);

export type ConversationScrollButtonProps = {
  className?: string;
  style?: CSSProperties;
  /** When set, the controls render here so they sit above the composer. */
  container?: HTMLElement | null;
};

// Back-to-top + "Jump to latest" controls (shared design with the Home chat).
export const ConversationScrollButton = ({
  className,
  style,
  container,
}: ConversationScrollButtonProps) => {
  const { atBottom, awayFromTop, toBottom, toTop } = useConversation();

  const controls = (
    <ScrollJumpControls
      className={cn(
        container ? "!static !left-auto !translate-x-0" : "bottom-4",
        className,
      )}
      style={style}
      showTop={awayFromTop}
      showLatest={!atBottom}
      onTop={toTop}
      onLatest={toBottom}
    />
  );
  return container ? createPortal(controls, container) : controls;
};

const getMessageText = (message: UIMessage): string =>
  message.parts
    .filter((part) => part.type === "text")
    .map((part) => part.text)
    .join("");

export type ConversationDownloadProps = Omit<
  ComponentProps<typeof Button>,
  "onClick"
> & {
  messages: UIMessage[];
  filename?: string;
  formatMessage?: (message: UIMessage, index: number) => string;
};

const defaultFormatMessage = (message: UIMessage): string => {
  const roleLabel =
    message.role.charAt(0).toUpperCase() + message.role.slice(1);
  return `**${roleLabel}:** ${getMessageText(message)}`;
};

export const messagesToMarkdown = (
  messages: UIMessage[],
  formatMessage: (
    message: UIMessage,
    index: number
  ) => string = defaultFormatMessage
): string => messages.map((msg, i) => formatMessage(msg, i)).join("\n\n");

export const ConversationDownload = ({
  messages,
  filename = "conversation.md",
  formatMessage = defaultFormatMessage,
  className,
  children,
  ...props
}: ConversationDownloadProps) => {
  const handleDownload = useCallback(() => {
    const markdown = messagesToMarkdown(messages, formatMessage);
    const blob = new Blob([markdown], { type: "text/markdown" });
    const url = URL.createObjectURL(blob);
    const link = document.createElement("a");
    link.href = url;
    link.download = filename;
    document.body.append(link);
    link.click();
    link.remove();
    URL.revokeObjectURL(url);
  }, [messages, filename, formatMessage]);

  return (
    <Button
      className={cn(
        "absolute top-4 right-4 rounded-md dark:bg-background row-hover",
        className
      )}
      onClick={handleDownload}
      size="icon"
      type="button"
      variant="outline"
      {...props}
    >
      {children ?? <DownloadIcon className="size-4" />}
    </Button>
  );
};

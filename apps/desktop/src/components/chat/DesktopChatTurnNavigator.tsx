import { useEffect, useState } from "react";
import { cn } from "@/lib/utils";

export interface ChatTurn {
  /** DOM id of the element that starts this turn. */
  id: string;
  preview: string;
}

interface DesktopChatTurnNavigatorProps {
  turns: ChatTurn[];
  onJumpToTurn: (turnId: string) => void;
  /** Controlled active turn. When omitted it follows the scroll position. */
  activeTurnId?: string | null;
  /** Scroll container used to work out which turn is in view. */
  getScrollElement?: () => HTMLElement | null;
  className?: string;
}

// One tick per message of yours at the right edge of the chat. Pointing at them
// lists the messages.
export function DesktopChatTurnNavigator({
  turns,
  onJumpToTurn,
  activeTurnId: controlledActive,
  getScrollElement,
  className,
}: DesktopChatTurnNavigatorProps) {
  const [trackedActive, setTrackedActive] = useState<string | null>(null);
  const activeTurnId = controlledActive ?? trackedActive;

  useEffect(() => {
    const root = getScrollElement?.();
    if (!root || turns.length < 2) return;

    const update = () => {
      const lastId = turns[turns.length - 1]?.id ?? null;
      // At the end of the thread the latest message is the one in play, even
      // when its bubble still sits below the top of the pane.
      const distanceFromBottom =
        root.scrollHeight - root.scrollTop - root.clientHeight;
      if (distanceFromBottom <= 48) {
        setTrackedActive(lastId);
        return;
      }
      // The turn whose message is at the top of the pane — the one the
      // reader is in. Later messages still lower on the screen stay inactive.
      const line = root.getBoundingClientRect().top + 96;
      let current: string | null = null;
      for (const turn of turns) {
        const el = document.getElementById(turn.id);
        if (el && el.getBoundingClientRect().top <= line) current = turn.id;
      }
      setTrackedActive(current ?? turns[0]?.id ?? null);
    };

    update();
    root.addEventListener("scroll", update, { passive: true });
    const observer = new ResizeObserver(update);
    observer.observe(root);
    return () => {
      root.removeEventListener("scroll", update);
      observer.disconnect();
    };
  }, [getScrollElement, turns]);

  if (turns.length < 2) return null;

  return (
    <aside aria-label="Your messages" className={cn("group/nav absolute top-1/2 right-2.5 z-30 -translate-y-1/2", className)}>
      <div className="pointer-events-none absolute top-1/2 right-full -translate-y-1/2 pr-1.5 opacity-0 transition-opacity duration-100 group-focus-within/nav:pointer-events-auto group-focus-within/nav:opacity-100 group-hover/nav:pointer-events-auto group-hover/nav:opacity-100">
        <div className="surface-overlay max-h-[50vh] w-72 overflow-y-auto p-1.5">
          {turns.map((turn) => (
            <button
              key={turn.id}
              type="button"
              aria-current={turn.id === activeTurnId}
              onClick={() => onJumpToTurn(turn.id)}
              className="block h-7 w-full truncate rounded-lg px-2.5 text-left text-label text-muted-foreground row-hover hover:text-foreground aria-[current=true]:text-foreground"
            >
              {turn.preview}
            </button>
          ))}
        </div>
      </div>
      <div className="flex max-h-[40vh] w-5 flex-col items-end overflow-hidden">
        {turns.map((turn) => (
          <button key={turn.id} type="button" tabIndex={-1} onClick={() => onJumpToTurn(turn.id)} aria-label={`Go to: ${turn.preview}`} className="group/tick flex h-2 min-h-1 w-full shrink items-center justify-end">
            <span className={cn("h-px transition-[width,background-color] duration-150", turn.id === activeTurnId ? "w-4 bg-foreground" : "w-2.5 bg-foreground/30 group-hover/tick:bg-foreground/70")} />
          </button>
        ))}
      </div>
    </aside>
  );
}

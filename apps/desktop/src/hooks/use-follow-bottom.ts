// Keeps a chat at its newest message while a reply comes in, until you scroll
// up. Scrolling back down, sending a message or opening a chat follows again.

import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";

/** Close enough to the end to count as being there. */
const NEAR = 48;

export type FollowBottom = ReturnType<typeof useFollowBottom>;

/**
 * `chat`: the chat on screen; opening another one starts at its end.
 * `lastSent`: changes when you send a message, which brings you back down
 * (null: nothing sent).
 */
export function useFollowBottom(chat: string | null, lastSent: string | number | null = null) {
  const [scroller, setScroller] = useState<HTMLElement | null>(null);
  const [content, setContent] = useState<HTMLElement | null>(null);
  const [atBottom, setAtBottom] = useState(true);
  const [awayFromTop, setAwayFromTop] = useState(false);
  const following = useRef(true);

  useEffect(() => {
    if (!scroller || !content) return;
    let lastTop = scroller.scrollTop;
    let held = false; // the mouse button is down in the chat
    let onScrollbar = false;
    let clickedAt = 0;

    const update = () => {
      const left = scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight;
      setAtBottom(left <= NEAR);
      setAwayFromTop(scroller.scrollTop > 400);
    };
    const onResize = () => {
      // Selecting text, or opening a card you just clicked, keeps the view still.
      const busy = (held && !window.getSelection()?.isCollapsed) || Date.now() - clickedAt < 300;
      if (following.current && !busy) scroller.scrollTop = scroller.scrollHeight;
      update();
    };
    const onScroll = () => {
      const top = scroller.scrollTop;
      const up = top < lastTop;
      const down = top > lastTop;
      lastTop = top;
      if (up && onScrollbar) following.current = false;
      if (down && scroller.scrollHeight - top - scroller.clientHeight <= NEAR) following.current = true;
      update();
    };
    const onWheel = (event: WheelEvent) => {
      if (event.deltaY >= 0 || Math.abs(event.deltaX) > -event.deltaY || scroller.scrollTop <= 0) return;
      // A code block or list that can still scroll up takes it first.
      for (let node = event.target as HTMLElement | null; node && node !== scroller; node = node.parentElement) {
        if (node.scrollTop > 0 && /auto|scroll/.test(getComputedStyle(node).overflowY)) return;
      }
      following.current = false;
    };
    const onKey = (event: KeyboardEvent) => {
      if (event.target instanceof HTMLElement && event.target.closest("input, textarea, [contenteditable]")) return;
      if (["PageUp", "ArrowUp", "Home"].includes(event.key)) following.current = false;
    };
    const onDown = (event: PointerEvent) => {
      held = true;
      onScrollbar = event.target === scroller;
    };
    const onUp = () => {
      held = false;
      onScrollbar = false;
    };
    const onClick = () => (clickedAt = Date.now());

    const observer = new ResizeObserver(onResize);
    // The border box also changes when the space kept for the composer does.
    observer.observe(content, { box: "border-box" });
    observer.observe(scroller);
    scroller.addEventListener("scroll", onScroll, { passive: true });
    scroller.addEventListener("wheel", onWheel, { passive: true });
    scroller.addEventListener("keydown", onKey);
    scroller.addEventListener("pointerdown", onDown);
    scroller.addEventListener("click", onClick);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onUp);
    return () => {
      observer.disconnect();
      scroller.removeEventListener("scroll", onScroll);
      scroller.removeEventListener("wheel", onWheel);
      scroller.removeEventListener("keydown", onKey);
      scroller.removeEventListener("pointerdown", onDown);
      scroller.removeEventListener("click", onClick);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onUp);
    };
  }, [scroller, content]);

  // biome-ignore lint/correctness/useExhaustiveDependencies: these are the moments to go to the end
  useLayoutEffect(() => {
    following.current = true;
    if (scroller) scroller.scrollTop = scroller.scrollHeight;
  }, [scroller, chat]);
  useLayoutEffect(() => {
    if (lastSent === null) return;
    following.current = true;
    if (scroller) scroller.scrollTop = scroller.scrollHeight;
  }, [scroller, lastSent]);

  const stop = useCallback(() => {
    following.current = false;
  }, []);
  const toBottom = useCallback(() => {
    following.current = true;
    scroller?.scrollTo({ top: scroller.scrollHeight, behavior: "smooth" });
  }, [scroller]);
  const toTop = useCallback(() => {
    following.current = false;
    scroller?.scrollTo({ top: 0, behavior: "smooth" });
  }, [scroller]);

  return { scroller, scrollerRef: setScroller, contentRef: setContent, atBottom, awayFromTop, stop, toBottom, toTop };
}

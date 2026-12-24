// One screen on the canvas: its HTML in a frame that can't run scripts. The
// app reads and edits the elements in it directly.

import { memo, useEffect, useLayoutEffect, useRef } from "react";
import { type Screen, screenDocument } from "@/lib/kode-designs";
import { serialize } from "./dom";

export type FrameRef = { body: HTMLElement; document: Document; height: number };

export const Frame = memo(function Frame({
  screen,
  onReady,
}: {
  screen: Screen;
  /** Called when the frame can be read, after every redraw, and with null when it goes. */
  onReady: (id: string, frame: FrameRef | null) => void;
}) {
  const frame = useRef<HTMLIFrameElement>(null);
  const shell = useRef(screenDocument({ name: screen.name, width: screen.width, html: "" }));

  const draw = () => {
    const document = frame.current?.contentDocument;
    if (!document?.body || !frame.current) return;
    // The edit that made this HTML already changed the elements; writing them
    // again would drop the selection and flicker.
    if (serialize(document.body) !== screen.html) document.body.innerHTML = screen.html;
    frame.current.style.height = `${screen.height}px`;
    const height = Math.max(screen.height, Math.min(document.documentElement.scrollHeight, 12_000));
    frame.current.style.height = `${height}px`;
    onReady(screen.id, { body: document.body, document, height });
  };
  const latest = useRef(draw);
  latest.current = draw;

  // biome-ignore lint/correctness/useExhaustiveDependencies: redraws when the screen's content or size changes
  useLayoutEffect(() => latest.current(), [screen.html, screen.height, screen.width]);
  useEffect(() => () => onReady(screen.id, null), [onReady, screen.id]);

  return (
    <iframe
      ref={frame}
      aria-label={screen.name}
      sandbox="allow-same-origin"
      srcDoc={shell.current}
      onLoad={() => latest.current()}
      tabIndex={-1}
      style={{ width: screen.width, height: screen.height, pointerEvents: "none" }}
      className="block border-0 bg-white"
    />
  );
});

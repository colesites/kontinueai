// Web addresses that look and act like links.

import { openUrl } from "@tauri-apps/plugin-opener";
import type { ComponentProps } from "react";
import { splitLinks } from "@/lib/links";
import { cn } from "@/lib/utils";

export function TextLink({ href, className, children, ...props }: ComponentProps<"a">) {
  return (
    <a
      {...props}
      href={href}
      onClick={(event) => {
        if (!href || !/^(?:https?:|mailto:)/i.test(href)) return;
        event.preventDefault();
        void openUrl(href).catch(() => window.open(href, "_blank"));
      }}
      className={cn("link", className)}
    >
      {children}
    </a>
  );
}

/** Plain text, its addresses as links. */
export function LinkedText({ children }: { children: string }) {
  let at = 0;
  return splitLinks(children).map((part) => {
    const key = at;
    at += part.text.length;
    return part.url ? (
      <TextLink key={key} href={part.url}>
        {part.text}
      </TextLink>
    ) : (
      part.text
    );
  });
}

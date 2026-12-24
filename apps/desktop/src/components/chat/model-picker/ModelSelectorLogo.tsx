// The mark of a lab or an agent, by its logo key or an icon's address.

import { useState } from "react";
import { cn } from "@/lib/utils";

/** Marks that ship with the app, so they show at once and offline. */
const OWN_LOGOS: Record<string, string> = {
  kontinue: "/kontinueai-icon.png",
  openai: "/openai.svg",
  google: "/gemini.svg",
  xai: "/grok.svg",
  deepseek: "/deepseek.svg",
  minimax: "/minimax.svg",
  alibaba: "/qwen.svg",
  zai: "/zai.svg",
};

export function ModelSelectorLogo({ provider, className }: { provider?: string; className?: string }) {
  const p = logoKey(provider || "kontinue");
  const [imgFailed, setImgFailed] = useState(false);
  // A full URL is an icon from elsewhere (ACP Registry agents).
  const isUrl = /^https?:\/\//.test(provider ?? "");
  const src = isUrl ? (provider as string) : (OWN_LOGOS[p] ?? `https://models.dev/logos/${p}.svg`);

  // Claude models show the Claude mark rather than Anthropic's wordmark.
  if (p === "anthropic") {
    return <img src="/claude-ai.svg" alt="Claude logo" className={cn("size-3.5 object-contain", className)} />;
  }

  if (p === "antigravity") {
    return <img src="/logos/antigravity.svg" alt="Antigravity logo" className={cn("size-3.5 object-contain", className)} />;
  }

  // Logos we ship ourselves, with a light and a dark version.
  if (p === "cursor") {
    return (
      <>
        <img src="/logos/cursor-light.svg" alt="Cursor logo" className={cn("size-3.5 object-contain dark:hidden", className)} />
        <img src="/logos/cursor-dark.svg" alt="" aria-hidden className={cn("hidden size-3.5 object-contain dark:block", className)} />
      </>
    );
  }

  if (!imgFailed) {
    return <img src={src} alt={`${p} logo`} onError={() => setImgFailed(true)} className={cn("size-3.5 object-contain", p in OWN_LOGOS ? "brightness-0 dark:invert" : "dark:invert", className)} />;
  }

  return (
    <span className={cn("grid size-3.5 place-items-center rounded bg-selected text-micro font-semibold", className)}>{isUrl ? "AI" : p.slice(0, 2).toUpperCase()}</span>
  );
}

/** Lowercase logo key; the ACP Registry's Antigravity icon becomes our own logo. */
function logoKey(provider: string): string {
  return /\/antigravity-acp\.svg$/i.test(provider) ? "antigravity" : provider.toLowerCase();
}

// A bot's face: a small head with an antenna. Eight of them, told apart by
// colour and eyes.

import type { Attention } from "@/lib/kode-attention";
import { cn } from "@/lib/utils";

const INK = "#17181a";
const eyes = {
  dots: (
    <>
      <circle cx="6.4" cy="10" r="1.35" />
      <circle cx="11.6" cy="10" r="1.35" />
    </>
  ),
  tall: (
    <>
      <rect x="5.5" y="7.9" width="1.9" height="4.2" rx="0.95" />
      <rect x="10.6" y="7.9" width="1.9" height="4.2" rx="0.95" />
    </>
  ),
  visor: <path d="M5.6 8.1h6.8a1.9 1.9 0 0 1 0 3.8H5.6a1.9 1.9 0 0 1 0-3.8Zm.4 1.3a.75.75 0 1 0 0 1.5.75.75 0 0 0 0-1.5Zm6 0a.75.75 0 1 0 0 1.5.75.75 0 0 0 0-1.5Z" fillRule="evenodd" />,
  happy: <path d="M4.9 10.7q1.5-2.3 3 0M10.1 10.7q1.5-2.3 3 0" fill="none" stroke={INK} strokeWidth="1.4" strokeLinecap="round" />,
  wink: (
    <>
      <circle cx="6.4" cy="10" r="1.35" />
      <path d="M10.3 10h2.7" stroke={INK} strokeWidth="1.4" strokeLinecap="round" />
    </>
  ),
  square: <path d="M5.2 8.8h2.4v2.4H5.2zM10.4 8.8h2.4v2.4h-2.4z" />,
  wide: (
    <>
      <circle cx="5.6" cy="10" r="1.2" />
      <circle cx="12.4" cy="10" r="1.2" />
      <path d="M8 11.6h2" stroke={INK} strokeWidth="1.1" strokeLinecap="round" />
    </>
  ),
  one: <path d="M9 7.6a2.4 2.4 0 1 1 0 4.8 2.4 2.4 0 0 1 0-4.8Zm0 1.5a.9.9 0 1 0 0 1.8.9.9 0 0 0 0-1.8Z" fillRule="evenodd" />,
};

// Light enough for dark eyes in both themes. No purple.
export const BOT_FACES: { colour: string; eyes: keyof typeof eyes }[] = [
  { colour: "#7fc4a5", eyes: "dots" },
  { colour: "#f0b95b", eyes: "happy" },
  { colour: "#7db7ea", eyes: "visor" },
  { colour: "#ee8f77", eyes: "tall" },
  { colour: "#c9ced6", eyes: "one" },
  { colour: "#c4cf6a", eyes: "wink" },
  { colour: "#6fc6cd", eyes: "square" },
  { colour: "#e6a3a0", eyes: "wide" },
];

const DOT = { needs: "bg-caution", working: "bg-live", done: "bg-success" } as const;
const LABEL = { needs: "Needs you", working: "Working", done: "Finished" } as const;

export function BotFace({ face, attention = null, className }: { face: number; attention?: Attention; className?: string }) {
  const look = BOT_FACES[((face % BOT_FACES.length) + BOT_FACES.length) % BOT_FACES.length];
  return (
    <span role={attention ? "img" : undefined} aria-label={attention ? LABEL[attention] : undefined} className={cn("relative block size-[18px] shrink-0", className)}>
      <svg viewBox="0 0 18 18" className="size-full" aria-hidden="true">
        <path d="M9 2.4v2.4" stroke={look.colour} strokeWidth="1.4" strokeLinecap="round" />
        <circle cx="9" cy="1.9" r="1.4" fill={look.colour} />
        <rect x="1.5" y="4.2" width="15" height="12.3" rx="4.6" fill={look.colour} />
        <g fill={INK}>{eyes[look.eyes]}</g>
      </svg>
      {attention ? <span className={cn("absolute -right-0.5 -bottom-0.5 size-2 rounded-full ring-2 ring-chrome", DOT[attention])} /> : null}
    </span>
  );
}

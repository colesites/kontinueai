// Real logos only: a project's own icon and the picture of the GitHub account
// a plugin or skill comes from (found in src-tauri/src/logos.rs). Without one
// the UI shows a plain outline icon, never an invented logo.

import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";

export type Logo = {
  src: string;
  /** A backdrop for a transparent logo that would vanish on this theme. */
  plate: "light" | "dark" | null;
};

const SIZE = 72;

/** What the pixels (RGBA) say: a pattern GitHub made up, or how it reads on black and white. */
export function readPixels(data: Uint8ClampedArray, side: number): { generated: boolean; plate: Logo["plate"] } {
  const at = (x: number, y: number) => (y * side + x) * 4;
  // GitHub's stand-in for a missing picture: one colour in a grid on #f0f0f0.
  const edge = side - 1;
  const isGrey = (i: number) => [0, 1, 2].every((c) => Math.abs((data[i + c] ?? 0) - 240) <= 2) && data[i + 3] === 255;
  let generated = [at(0, 0), at(edge, 0), at(0, edge), at(edge, edge), at(edge >> 1, 0), at(0, edge >> 1)].every(isGrey);
  let ink: number[] | null = null;
  let inked = 0;
  let clear = 0;
  let light = 0;
  let solid = 0;
  for (let i = 0; i < data.length; i += 4) {
    const [r = 0, g = 0, b = 0, a = 0] = [data[i], data[i + 1], data[i + 2], data[i + 3]];
    if (a < 40) {
      clear++;
      continue;
    }
    solid++;
    light += (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255;
    if (!generated || isGrey(i)) continue;
    // Blended edge pixels sit between the two colours; count only clear inks.
    if (!ink && r + g + b < 640) ink = [r, g, b];
    if (ink && [r, g, b].every((value, c) => Math.abs(value - (ink?.[c] ?? 0)) <= 6)) inked++;
  }
  const pixels = side * side;
  if (generated) {
    const grey = Array.from({ length: pixels }, (_, i) => isGrey(i * 4)).filter(Boolean).length;
    generated = inked > pixels * 0.08 && inked + grey > pixels * 0.8;
  }
  const mean = solid ? light / solid : 0.5;
  const seeThrough = clear > pixels * 0.12;
  return { generated, plate: !seeThrough ? null : mean < 0.22 ? "light" : mean > 0.85 ? "dark" : null };
}

/** Shrinks a logo to what's shown and looks at it; null for a made-up one. */
async function prepare(src: string): Promise<Logo | null> {
  const image = new Image();
  image.src = src;
  await image.decode();
  const canvas = document.createElement("canvas");
  canvas.width = SIZE;
  canvas.height = SIZE;
  const context = canvas.getContext("2d", { willReadFrequently: true });
  if (!context) return { src, plate: null };
  const width = image.naturalWidth || SIZE;
  const height = image.naturalHeight || SIZE;
  const scale = SIZE / Math.max(width, height);
  const draw = () => {
    context.clearRect(0, 0, SIZE, SIZE);
    context.drawImage(image, (SIZE - width * scale) / 2, (SIZE - height * scale) / 2, width * scale, height * scale);
  };
  // Smoothing mixes in new colours, so look first and draw it nicely after.
  context.imageSmoothingEnabled = false;
  draw();
  const { generated, plate } = readPixels(context.getImageData(0, 0, SIZE, SIZE).data, SIZE);
  context.imageSmoothingEnabled = true;
  context.imageSmoothingQuality = "high";
  draw();
  if (generated) return null;
  // SVGs stay as they are: sharp at any size.
  return { src: src.startsWith("data:image/svg") ? src : canvas.toDataURL("image/png"), plate };
}

const known = new Map<string, Logo | null>();
const loading = new Map<string, Promise<Logo | null>>();
let running = 0;
const waiting: (() => void)[] = [];

/** A few at a time: a marketplace shows hundreds. */
async function turn<T>(work: () => Promise<T>): Promise<T> {
  if (running >= 6) await new Promise<void>((resolve) => waiting.push(resolve));
  running++;
  try {
    return await work();
  } finally {
    running--;
    waiting.shift()?.();
  }
}

function load(command: "kode_project_icon" | "kode_publisher_logo", args: Record<string, string>, key: string): Promise<Logo | null> {
  let request = loading.get(key);
  if (!request) {
    request = turn(async () => {
      const src = await invoke<string | null>(command, args);
      const logo = src ? await prepare(src).catch(() => null) : null;
      known.set(key, logo);
      return logo;
    });
    loading.set(key, request);
    // Offline or busy: ask again next time it's shown.
    request.catch(() => loading.delete(key));
  }
  return request;
}

function useLogo(command: "kode_project_icon" | "kode_publisher_logo", name: string, value: string | null | undefined): Logo | null {
  const key = value ? `${command}:${value}` : "";
  const [loaded, setLoaded] = useState<{ key: string; logo: Logo | null } | null>(null);
  useEffect(() => {
    if (!value || known.has(key)) return;
    let current = true;
    load(command, { [name]: value }, key).then(
      (logo) => current && setLoaded({ key, logo }),
      () => {},
    );
    return () => {
      current = false;
    };
  }, [command, key, name, value]);
  if (!key) return null;
  return known.get(key) ?? (loaded?.key === key ? loaded.logo : null);
}

export const useProjectIcon = (path: string | null | undefined) => useLogo("kode_project_icon", "path", path);
export const usePublisherLogo = (owner: string | null | undefined) => useLogo("kode_publisher_logo", "owner", owner);

/** Plugins Anthropic keeps in its own repositories for other makers and languages. */
const MADE_FOR: Record<string, string> = {
  apollo: "apolloio",
  asana: "Asana",
  "clangd-lsp": "llvm",
  "cocounsel-legal": "thomsonreuters",
  context7: "upstash",
  "csharp-lsp": "dotnet",
  discord: "discord",
  firebase: "firebase",
  github: "github",
  gitlab: "gitlabhq",
  "gopls-lsp": "golang",
  "jdtls-lsp": "openjdk",
  "kotlin-lsp": "Kotlin",
  "laravel-boost": "laravel",
  linear: "linear",
  "lua-lsp": "LuaLS",
  "php-lsp": "php",
  playwright: "microsoft",
  "pyright-lsp": "python",
  "ruby-lsp": "ruby",
  "rust-analyzer-lsp": "rust-lang",
  "slack-by-salesforce": "slackhq",
  "swift-lsp": "swiftlang",
  telegram: "telegramdesktop",
  terraform: "hashicorp",
  "typescript-lsp": "microsoft",
  "zoom-plugin": "zoom",
};

/** The GitHub account in "owner/repo", a GitHub URL or a "…#path=" reference. */
export function ownerOf(source: string | null | undefined): string | null {
  const text = (source ?? "").trim().split("#")[0] ?? "";
  const github = text.match(/github\.com[:/]([\w-]+)(?:\/|$)/i);
  if (github) return github[1] ?? null;
  return text.match(/^([\w-]+)\/[\w.-]+(?:\/|$)/)?.[1] ?? null;
}

/** Whose logo a plugin wears: its maker's, from where it's published. */
export function pluginOwner(name: string, source: string | null | undefined): string | null {
  const owner = ownerOf(source);
  return owner?.toLowerCase() === "anthropics" ? (MADE_FOR[name] ?? owner) : owner;
}

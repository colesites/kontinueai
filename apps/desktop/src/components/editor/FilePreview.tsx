// How a Markdown or SVG file looks, over its editor and following every edit.

import { invoke } from "@tauri-apps/api/core";
import type { editor } from "monaco-editor";
import { defaultRehypePlugins } from "streamdown";
import { type ComponentProps, useDeferredValue, useEffect, useMemo, useState } from "react";
import { MarkdownResponse } from "@/components/ai-elements/message";
import { openExternal } from "@/components/settings/settings-ui";
import { extensionOf } from "./file-icon";
import { Picture } from "./Picture";

const MARKDOWN = new Set(["md", "markdown"]);

export const canPreview = (path: string) => MARKDOWN.has(extensionOf(path)) || extensionOf(path) === "svg";

export function FilePreview({ root, path, model, onOpenFile }: { root: string; path: string; model: editor.ITextModel; onOpenFile?: (path: string) => void }) {
  const [text, setText] = useState(() => model.getValue());
  useEffect(() => {
    setText(model.getValue());
    const listener = model.onDidChangeContent(() => setText(model.getValue()));
    return () => listener.dispose();
  }, [model]);
  const shown = useDeferredValue(text);
  return (
    <div className="absolute inset-0 z-10 flex flex-col overflow-hidden bg-background">
      {MARKDOWN.has(extensionOf(path)) ? <Markdown root={root} path={path} text={shown} onOpenFile={onOpenFile} /> : <Svg text={shown} name={path} />}
    </div>
  );
}

function Svg({ text, name }: { text: string; name: string }) {
  // In an <img>, so nothing inside it runs.
  const url = useMemo(() => `data:image/svg+xml;utf8,${encodeURIComponent(text)}`, [text]);
  return <Picture url={url} name={name} />;
}

/** `./img/a.png` in docs/guide.md is docs/img/a.png; null when it points outside the project. */
export function resolvePath(from: string, link: string): string | null {
  const target = decodeURIComponent(link.split(/[?#]/, 1)[0]);
  const parts = target.startsWith("/") ? [] : from.split("/").slice(0, -1);
  for (const part of target.split("/")) {
    if (part === "..") {
      if (parts.length === 0) return null;
      parts.pop();
    } else if (part && part !== ".") parts.push(part);
  }
  return parts.join("/") || null;
}

type Node = { tagName?: string; properties?: Record<string, unknown>; children?: Node[] };

/** Links and pictures relative to this file, before the renderer reads them as relative to the site. */
const fromFile = (path: string) => () => (tree: Node) => {
  const visit = (node: Node) => {
    const key = node.tagName === "a" ? "href" : node.tagName === "img" ? "src" : null;
    const link = key ? node.properties?.[key] : null;
    if (key && node.properties && typeof link === "string" && link && !isWeb(link) && !link.startsWith("#")) {
      const target = resolvePath(path, link);
      if (target) node.properties[key] = `/${encodeURI(target)}`;
    }
    node.children?.forEach(visit);
  };
  visit(tree);
};

const isWeb = (link: string) => /^(?:[a-z][a-z0-9+.-]*:|\/\/)/i.test(link);

function Markdown({ root, path, text, onOpenFile }: { root: string; path: string; text: string; onOpenFile?: (path: string) => void }) {
  const components = useMemo(
    () => ({
      a: ({ href = "", children }: ComponentProps<"a">) => (
        <a
          href={href}
          title={href}
          onClick={(event) => {
            event.preventDefault();
            if (isWeb(href)) return openExternal(href);
            if (href.startsWith("#")) return;
            const target = resolvePath("", href);
            if (target) onOpenFile?.(target);
          }}
          className="underline decoration-edge-strong underline-offset-3 hover:decoration-current"
        >
          {children}
        </a>
      ),
      img: ({ src, alt, width, height }: ComponentProps<"img">) => <ProjectImage root={root} src={typeof src === "string" ? src : ""} alt={alt ?? ""} width={width} height={height} />,
    }),
    [root, onOpenFile],
  );
  const plugins = useMemo(() => {
    const { raw, sanitize, harden } = defaultRehypePlugins;
    return [raw, sanitize, fromFile(path), harden];
  }, [path]);
  // Front matter is for tools, not readers.
  const body = text.replace(/^---\r?\n[\s\S]*?\r?\n---\r?\n/, "");
  return (
    <div className="min-h-0 flex-1 overflow-y-auto">
      <div className="mx-auto w-full max-w-[760px] px-8 py-8 text-lead leading-relaxed">
        <MarkdownResponse components={components as never} rehypePlugins={plugins as never}>{body}</MarkdownResponse>
      </div>
    </div>
  );
}

function ProjectImage({ root, src, alt, width, height }: { root: string; src: string; alt: string; width?: number | string; height?: number | string }) {
  const [url, setUrl] = useState(isWeb(src) ? src : null);
  useEffect(() => {
    if (isWeb(src)) return setUrl(src);
    const target = resolvePath("", src);
    if (!target) return;
    let gone = false;
    let made: string | null = null;
    invoke<ArrayBuffer>("kode_read_media", { root, path: target }).then(
      (bytes) => {
        if (gone) return;
        made = URL.createObjectURL(new Blob([bytes], { type: extensionOf(target) === "svg" ? "image/svg+xml" : "" }));
        setUrl(made);
      },
      () => undefined,
    );
    return () => {
      gone = true;
      if (made) URL.revokeObjectURL(made);
    };
  }, [root, src]);
  return url ? <img src={url} alt={alt} width={width} height={height} className="my-2 inline-block max-w-full rounded-lg" /> : <span className="text-label text-faint">{alt || src}</span>;
}

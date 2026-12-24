// One open file: a picture, PDF, sound or video as itself, anything else in
// the editor (which also previews Markdown and SVG).

import { invoke } from "@tauri-apps/api/core";
import { Loader2 } from "lucide-react";
import { type ReactNode, useEffect, useState } from "react";
import { errorText } from "@/components/panel/panel-api";
import { runCommand } from "@/lib/kode-keybindings";
import { fileTab, keepTab } from "@/lib/kode-panes";
import { onProjectChanged } from "@/lib/project-watch";
import { setUnsaved } from "@/lib/unsaved-files";
import { FileEditor } from "./CodeEditor";
import { extensionOf } from "./file-icon";
import { Picture } from "./Picture";

const MEDIA: Record<string, { kind: "image" | "pdf" | "video" | "audio"; type: string }> = {
  png: { kind: "image", type: "image/png" },
  jpg: { kind: "image", type: "image/jpeg" },
  jpeg: { kind: "image", type: "image/jpeg" },
  gif: { kind: "image", type: "image/gif" },
  webp: { kind: "image", type: "image/webp" },
  avif: { kind: "image", type: "image/avif" },
  bmp: { kind: "image", type: "image/bmp" },
  ico: { kind: "image", type: "image/x-icon" },
  heic: { kind: "image", type: "image/heic" },
  pdf: { kind: "pdf", type: "application/pdf" },
  mp4: { kind: "video", type: "video/mp4" },
  m4v: { kind: "video", type: "video/mp4" },
  mov: { kind: "video", type: "video/quicktime" },
  webm: { kind: "video", type: "video/webm" },
  mp3: { kind: "audio", type: "audio/mpeg" },
  m4a: { kind: "audio", type: "audio/mp4" },
  wav: { kind: "audio", type: "audio/wav" },
  ogg: { kind: "audio", type: "audio/ogg" },
  flac: { kind: "audio", type: "audio/flac" },
};

export function FileView({ root, path, active, onOpenFile }: { root: string; path: string; active: boolean; onOpenFile: (path: string) => void }) {
  const tab = fileTab(root, path);
  useEffect(() => () => setUnsaved(tab, false), [tab]);
  const media = MEDIA[extensionOf(path)];
  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: the editor's own tab keys
    <div
      className="flex min-h-0 flex-1 flex-col"
      onKeyDown={(event) => {
        if (!(event.metaKey || event.ctrlKey) || !event.shiftKey || event.altKey) return;
        if (event.code !== "BracketLeft" && event.code !== "BracketRight") return;
        event.preventDefault();
        runCommand(event.code === "BracketLeft" ? "tab.previous" : "tab.next");
      }}
    >
      {media ? (
        <Media key={tab} root={root} path={path} {...media} />
      ) : (
        <FileEditor
          key={tab}
          root={root}
          path={path}
          active={active}
          onOpenFile={onOpenFile}
          onQuickOpen={() => runCommand("file.goTo")}
          onDirty={(dirty) => {
            setUnsaved(tab, dirty);
            if (dirty) keepTab(tab);
          }}
        />
      )}
    </div>
  );
}

function Media({ root, path, kind, type }: { root: string; path: string; kind: "image" | "pdf" | "video" | "audio"; type: string }) {
  const [file, setFile] = useState<{ url: string; size: number } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [tick, setTick] = useState(0);

  useEffect(
    () =>
      onProjectChanged((change) => {
        if (change.root === root && (change.overflow || change.paths.includes(path))) setTick((now) => now + 1);
      }),
    [root, path],
  );

  // biome-ignore lint/correctness/useExhaustiveDependencies: `tick` reads the file again after it changed
  useEffect(() => {
    let gone = false;
    let url: string | null = null;
    invoke<ArrayBuffer>("kode_read_media", { root, path }).then(
      (bytes) => {
        if (gone) return;
        url = URL.createObjectURL(new Blob([bytes], { type }));
        setFile({ url, size: bytes.byteLength });
        setError(null);
      },
      (caught) => !gone && setError(errorText(caught)),
    );
    return () => {
      gone = true;
      if (url) URL.revokeObjectURL(url);
    };
  }, [root, path, type, tick]);

  if (error) return <Middle>{error}</Middle>;
  if (!file)
    return (
      <Middle>
        <Loader2 size={15} className="animate-spin" />
      </Middle>
    );
  if (kind === "image") return <Picture {...file} name={path} />;
  if (kind === "pdf") return <iframe src={file.url} title={path} className="min-h-0 w-full flex-1 border-0 bg-white" />;
  return (
    <Middle>
      {kind === "video" ? (
        // biome-ignore lint/a11y/useMediaCaption: a project's own file
        <video src={file.url} controls className="max-h-full max-w-full rounded-xl" />
      ) : (
        // biome-ignore lint/a11y/useMediaCaption: a project's own file
        <audio src={file.url} controls />
      )}
    </Middle>
  );
}

function Middle({ children }: { children: ReactNode }) {
  return <div className="grid min-h-0 flex-1 place-items-center p-6 text-center text-body text-muted-foreground">{children}</div>;
}

// Screens and the layers inside them, as a tree.

import { ChevronRight, Image, type LucideIcon, Smartphone, Square, Type } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { cn } from "@/lib/utils";
import { isText, layerName, layersOf, pathOf, samePath } from "./dom";
import type { DesignEditor } from "./use-design-editor";

const iconFor = (element: Element): LucideIcon => (/^(img|svg)$/i.test(element.tagName) ? Image : isText(element) ? Type : Square);

function Row({ name, icon: Icon, depth, open, selected, onToggle, onSelect }: { name: string; icon: LucideIcon; depth: number; open: boolean | null; selected: boolean; onToggle: () => void; onSelect: () => void }) {
  const row = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (selected) row.current?.scrollIntoView({ block: "nearest" });
  }, [selected]);
  return (
    <div ref={row} className={cn("flex h-7 items-center rounded-lg pr-2 text-label", selected ? "bg-selected text-foreground" : "text-muted-foreground row-hover")} style={{ paddingLeft: 4 + depth * 12 }}>
      <button type="button" aria-label={open ? "Close" : "Open"} onClick={onToggle} className={cn("grid size-5 shrink-0 place-items-center", open === null && "invisible")}>
        <ChevronRight size={11} className={cn("transition-transform", open && "rotate-90")} />
      </button>
      <button type="button" onClick={onSelect} className="flex min-w-0 flex-1 items-center gap-1.5 text-left">
        <Icon size={12} strokeWidth={1.6} className="shrink-0" />
        <span className="truncate">{name}</span>
      </button>
    </div>
  );
}

export function Layers({ editor }: { editor: DesignEditor }) {
  const [closed, setClosed] = useState<Set<string>>(new Set());
  const [opened, setOpened] = useState<Set<string>>(new Set());
  const { design, frames, selection, setSelection } = editor;
  const toggle = (set: (change: (now: Set<string>) => Set<string>) => void, key: string) =>
    set((now) => {
      const next = new Set(now);
      if (!next.delete(key)) next.add(key);
      return next;
    });

  const tree = (screen: string, element: Element, depth: number): React.ReactNode =>
    layersOf(element).map((layer) => {
      const path = pathOf(layer);
      const key = `${screen}:${path.join(".")}`;
      const children = /^svg$/i.test(layer.tagName) || isText(layer) ? [] : layersOf(layer);
      // A selected layer's parents open, so it can be seen in the tree.
      const holdsSelection = selection?.screen === screen && !!selection.path && selection.path.length > path.length && samePath(selection.path.slice(0, path.length), path);
      const open = opened.has(key) || holdsSelection;
      return (
        <div key={key}>
          <Row name={layerName(layer)} icon={iconFor(layer)} depth={depth} open={children.length ? open : null} selected={selection?.screen === screen && samePath(selection.path, path) && path.length > 0} onToggle={() => toggle(setOpened, key)} onSelect={() => setSelection({ screen, path })} />
          {open && children.length ? tree(screen, layer, depth + 1) : null}
        </div>
      );
    });

  if (design.screens.length === 0) return <p className="px-4 py-4 text-label text-muted-foreground">No screens yet.</p>;
  return (
    <div className="px-2 py-2">
      {design.screens.map((screen) => {
        const body = frames.current.get(screen.id)?.body;
        const layers = body ? layersOf(body) : [];
        const root = layers.length === 1 ? layers[0] : body;
        const open = !closed.has(screen.id);
        return (
          <div key={screen.id}>
            <Row name={screen.name} icon={Smartphone} depth={0} open={open} selected={selection?.screen === screen.id && !selection.path?.length} onToggle={() => toggle(setClosed, screen.id)} onSelect={() => setSelection({ screen: screen.id, path: null })} />
            {open && root ? tree(screen.id, root, 1) : null}
          </div>
        );
      })}
    </div>
  );
}

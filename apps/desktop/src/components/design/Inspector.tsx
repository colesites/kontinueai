// The right side of the editor: the selected layer's size, layout, text, fill
// and border, or the screen's own size when no layer is selected.

import { AlignCenter, AlignLeft, AlignRight, ArrowDown, ArrowRight, Check, Copy } from "lucide-react";
import { type ReactNode, useEffect, useMemo, useRef, useState } from "react";
import { Segmented, Select } from "@/components/settings/settings-ui";
import { readTokens, SIZES } from "@/lib/kode-designs";
import { cn } from "@/lib/utils";
import { isText, layerName, layersOf, toHex } from "./dom";
import type { DesignEditor } from "./use-design-editor";

const field = "flex h-7 min-w-0 items-center gap-1.5 rounded-lg border border-transparent bg-hover px-2 text-label focus-within:border-ring";

/** A number with its unit. Drag the label or use the arrows to change it. */
function NumberField({ label, value, unit = "px", min = 0, step = 1, placeholder, onChange, title }: { label: ReactNode; value: number | null; unit?: string; min?: number; step?: number; placeholder?: string; onChange: (value: number | null) => void; title: string }) {
  const [text, setText] = useState(value === null ? "" : String(value));
  const focused = useRef(false);
  useEffect(() => {
    if (!focused.current) setText(value === null ? "" : String(value));
  }, [value]);
  const bump = (by: number) => {
    const next = Math.max(min, Math.round(((value ?? 0) + by) * 100) / 100);
    setText(String(next));
    onChange(next);
  };
  return (
    <label className={field} title={title}>
      <span
        className="shrink-0 cursor-ew-resize text-faint select-none"
        onPointerDown={(event) => {
          event.preventDefault();
          const target = event.currentTarget;
          target.setPointerCapture(event.pointerId);
          const from = event.clientX;
          const start = value ?? 0;
          const move = (moved: PointerEvent) => onChange(Math.max(min, Math.round((start + Math.round((moved.clientX - from) / 2) * step) * 100) / 100));
          const up = () => {
            target.removeEventListener("pointermove", move);
            target.removeEventListener("pointerup", up);
          };
          target.addEventListener("pointermove", move);
          target.addEventListener("pointerup", up);
        }}
      >
        {label}
      </span>
      <input
        value={text}
        aria-label={title}
        placeholder={placeholder}
        inputMode="decimal"
        onFocus={(event) => {
          focused.current = true;
          event.target.select();
        }}
        onBlur={() => {
          focused.current = false;
          setText(value === null ? "" : String(value));
        }}
        onChange={(event) => {
          setText(event.target.value);
          if (!event.target.value.trim()) return onChange(null);
          const next = Number.parseFloat(event.target.value);
          if (Number.isFinite(next) && next >= min) onChange(next);
        }}
        onKeyDown={(event) => {
          if (event.key === "Enter") event.currentTarget.blur();
          if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return;
          event.preventDefault();
          bump((event.key === "ArrowUp" ? 1 : -1) * step * (event.shiftKey ? 10 : 1));
        }}
        className="tnum w-full min-w-0 bg-transparent outline-none placeholder:text-faint"
      />
      {unit && value !== null ? <span className="text-faint">{unit}</span> : null}
    </label>
  );
}

function ColorField({ title, value, onChange, swatches }: { title: string; value: string | null; onChange: (value: string | null) => void; swatches: string[] }) {
  const [text, setText] = useState(value ?? "");
  useEffect(() => setText(value ?? ""), [value]);
  return (
    <div>
      <div className={field}>
        <label className="relative size-4 shrink-0 overflow-hidden rounded-[5px] border border-edge-strong" style={{ background: value ?? "transparent" }}>
          <input type="color" aria-label={title} value={(value ?? "#ffffff").slice(0, 7)} onChange={(event) => onChange(event.target.value)} className="absolute -inset-2 cursor-pointer opacity-0" />
        </label>
        <input
          value={text}
          aria-label={`${title} hex`}
          placeholder="None"
          onChange={(event) => {
            setText(event.target.value);
            const next = event.target.value.trim().replace(/^#?/, "#");
            if (event.target.value.trim() === "") onChange(null);
            else if (/^#([0-9a-f]{3}|[0-9a-f]{6}|[0-9a-f]{8})$/i.test(next)) onChange(next);
          }}
          className="w-full min-w-0 bg-transparent font-mono text-caption outline-none placeholder:text-faint"
        />
      </div>
      {swatches.length ? (
        <div className="mt-1.5 flex flex-wrap gap-1">
          {swatches.map((color) => (
            <button key={color} type="button" title={color} aria-label={`${title} ${color}`} onClick={() => onChange(color)} className={cn("size-4 rounded-[5px] border border-edge-strong", color === value && "ring-1 ring-ring ring-offset-1 ring-offset-pane")} style={{ background: color }} />
          ))}
        </div>
      ) : null}
    </div>
  );
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="border-b border-edge px-3.5 py-3">
      <h3 className="mb-2 text-label font-medium">{title}</h3>
      <div className="space-y-2">{children}</div>
    </section>
  );
}

const px = (value: string): number | null => {
  const number = Number.parseFloat(value);
  return Number.isFinite(number) ? Math.round(number * 100) / 100 : null;
};

const SHADOWS = [
  { value: "none", label: "None" },
  { value: "0 1px 2px rgba(0,0,0,0.08)", label: "Small" },
  { value: "0 8px 24px -8px rgba(0,0,0,0.18)", label: "Medium" },
  { value: "0 24px 56px -16px rgba(0,0,0,0.28)", label: "Large" },
];

function LayerInspector({ editor, element }: { editor: DesignEditor; element: HTMLElement }) {
  const swatches = useMemo(() => readTokens(editor.design.screens).colors.map(([color]) => color).filter((color) => color.startsWith("#")).slice(0, 14), [editor.design.screens]);
  const style = element.ownerDocument.defaultView?.getComputedStyle(element);
  if (!style) return null;
  const box = element.getBoundingClientRect();
  const { style: set } = editor;
  const text = isText(element);
  const holds = layersOf(element).length > 0;
  const flex = style.display.includes("flex");
  const row = flex && style.flexDirection.startsWith("row");
  const sizing = (own: string) => (own === "100%" ? "fill" : own === "fit-content" || own === "auto" || own === "" ? "hug" : "fixed");
  const sizeOptions = [
    { value: "fixed", label: "Fixed" },
    { value: "fill", label: "Fill" },
    { value: "hug", label: "Fit" },
  ];
  return (
    <>
      <Section title="Size">
        <div className="grid grid-cols-2 gap-2">
          <NumberField title="Width" label="W" value={Math.round(box.width)} min={1} onChange={(value) => set({ width: value === null ? null : `${value}px` })} />
          <NumberField title="Height" label="H" value={Math.round(box.height)} min={1} onChange={(value) => set({ height: value === null ? null : `${value}px` })} />
          <Select value={sizing(element.style.width)} options={sizeOptions} minWidth={0} onChange={(value) => set({ width: value === "fill" ? "100%" : value === "hug" ? "fit-content" : `${Math.round(box.width)}px` })} />
          <Select value={sizing(element.style.height)} options={sizeOptions} minWidth={0} onChange={(value) => set({ height: value === "fill" ? "100%" : value === "hug" ? "auto" : `${Math.round(box.height)}px` })} />
        </div>
      </Section>

      <Section title="Layout">
        {holds ? (
          <>
            <Segmented
              value={flex ? (row ? "row" : "column") : style.display.includes("grid") ? "grid" : "block"}
              options={[
                { value: "column", label: <ArrowDown size={13} aria-label="Down" /> },
                { value: "row", label: <ArrowRight size={13} aria-label="Across" /> },
                { value: "grid", label: "Grid" },
                { value: "block", label: "Block" },
              ]}
              onChange={(value) => set(value === "grid" ? { display: "grid", "flex-direction": null } : value === "block" ? { display: "block", "flex-direction": null } : { display: "flex", "flex-direction": value })}
            />
            {flex || style.display.includes("grid") ? (
              <div className="grid grid-cols-2 gap-2">
                <Select
                  value={["flex-start", "center", "flex-end", "stretch"].includes(style.alignItems) ? style.alignItems : "stretch"}
                  options={[{ value: "flex-start", label: "Start" }, { value: "center", label: "Centre" }, { value: "flex-end", label: "End" }, { value: "stretch", label: "Stretch" }]}
                  minWidth={0}
                  onChange={(value) => set({ "align-items": value })}
                />
                <Select
                  value={["flex-start", "center", "flex-end", "space-between"].includes(style.justifyContent) ? style.justifyContent : "flex-start"}
                  options={[{ value: "flex-start", label: "Pack start" }, { value: "center", label: "Pack centre" }, { value: "flex-end", label: "Pack end" }, { value: "space-between", label: "Spread" }]}
                  minWidth={0}
                  onChange={(value) => set({ "justify-content": value })}
                />
                <NumberField title="Gap" label="Gap" value={px(style.rowGap) ?? 0} onChange={(value) => set({ gap: value === null ? null : `${value}px` })} />
              </div>
            ) : null}
          </>
        ) : null}
        <div className="grid grid-cols-2 gap-2">
          <NumberField title="Padding left and right" label="Pad ↔" value={px(style.paddingLeft)} onChange={(value) => set({ "padding-left": value === null ? null : `${value}px`, "padding-right": value === null ? null : `${value}px` })} />
          <NumberField title="Padding top and bottom" label="Pad ↕" value={px(style.paddingTop)} onChange={(value) => set({ "padding-top": value === null ? null : `${value}px`, "padding-bottom": value === null ? null : `${value}px` })} />
        </div>
      </Section>

      {text || element.textContent?.trim() ? (
        <Section title="Text">
          <div className="grid grid-cols-2 gap-2">
            <NumberField title="Text size" label="Size" value={px(style.fontSize)} min={1} onChange={(value) => set({ "font-size": value === null ? null : `${value}px` })} />
            <NumberField title="Line height" label="Line" unit="" step={0.05} value={style.lineHeight === "normal" ? null : Math.round((Number.parseFloat(style.lineHeight) / Number.parseFloat(style.fontSize)) * 100) / 100} placeholder="Auto" onChange={(value) => set({ "line-height": value === null ? null : String(value) })} />
            <Select
              value={String(Math.round(Number(style.fontWeight) / 100) * 100)}
              options={[{ value: "400", label: "Regular" }, { value: "500", label: "Medium" }, { value: "600", label: "Semibold" }, { value: "700", label: "Bold" }, { value: "800", label: "Heavy" }]}
              minWidth={0}
              onChange={(value) => set({ "font-weight": value })}
            />
            <NumberField title="Letter spacing" label="Space" min={-20} step={0.1} value={style.letterSpacing === "normal" ? 0 : px(style.letterSpacing)} onChange={(value) => set({ "letter-spacing": value === null ? null : `${value}px` })} />
          </div>
          <Segmented
            value={style.textAlign === "center" ? "center" : style.textAlign === "right" || style.textAlign === "end" ? "right" : "left"}
            options={[
              { value: "left", label: <AlignLeft size={13} aria-label="Left" /> },
              { value: "center", label: <AlignCenter size={13} aria-label="Centre" /> },
              { value: "right", label: <AlignRight size={13} aria-label="Right" /> },
            ]}
            onChange={(value) => set({ "text-align": value })}
          />
          <ColorField title="Text color" value={toHex(style.color)} swatches={swatches} onChange={(value) => set({ color: value })} />
        </Section>
      ) : null}

      <Section title="Fill">
        <ColorField title="Fill" value={toHex(style.backgroundColor)} swatches={swatches} onChange={(value) => set({ background: value ?? "transparent" })} />
      </Section>

      <Section title="Border">
        <div className="grid grid-cols-2 gap-2">
          <NumberField title="Border width" label="Line" value={px(style.borderTopWidth)} onChange={(value) => set({ border: value ? `${value}px solid ${toHex(style.borderTopColor) ?? "#d4d4d4"}` : "none" })} />
          <NumberField title="Corner radius" label="Corner" value={px(style.borderTopLeftRadius)} onChange={(value) => set({ "border-radius": value === null ? null : `${value}px` })} />
        </div>
        {px(style.borderTopWidth) ? <ColorField title="Border color" value={toHex(style.borderTopColor)} swatches={[]} onChange={(value) => set({ "border-color": value })} /> : null}
      </Section>

      <Section title="Effects">
        <div className="grid grid-cols-2 gap-2">
          <NumberField title="Opacity" label="Opacity" unit="%" value={Math.round(Number(style.opacity) * 100)} onChange={(value) => set({ opacity: value === null || value >= 100 ? null : String(value / 100) })} />
          <Select
            value={style.boxShadow === "none" ? "none" : (SHADOWS.find((shadow) => shadow.value === element.style.boxShadow)?.value ?? "own")}
            options={[...SHADOWS, ...(style.boxShadow !== "none" && !SHADOWS.some((shadow) => shadow.value === element.style.boxShadow) ? [{ value: "own", label: "Own shadow" }] : [])]}
            minWidth={0}
            onChange={(value) => value !== "own" && set({ "box-shadow": value })}
          />
        </div>
      </Section>
    </>
  );
}

function ScreenInspector({ editor }: { editor: DesignEditor }) {
  const { screen } = editor;
  if (!screen) return null;
  const change = (patch: Partial<typeof screen>, key: string) => editor.change((screens) => screens.map((item) => (item.id === screen.id ? { ...item, ...patch } : item)), key);
  const preset = SIZES.find((size) => size.width === screen.width && size.height === screen.height);
  return (
    <>
      <Section title="Screen">
        <input value={screen.name} aria-label="Screen name" onChange={(event) => change({ name: event.target.value }, `name:${screen.id}`)} className="h-7 w-full rounded-lg border border-transparent bg-hover px-2 text-label outline-none focus:border-ring" />
        <div className="grid grid-cols-2 gap-2">
          <NumberField title="Width" label="W" value={screen.width} min={40} onChange={(width) => width && change({ width }, "width")} />
          <NumberField title="Height" label="H" value={screen.height} min={40} onChange={(height) => height && change({ height }, "height")} />
        </div>
        <Segmented
          value={preset?.label ?? ""}
          options={SIZES.map((size) => ({ value: size.label as string, label: size.label }))}
          onChange={(value) => {
            const size = SIZES.find((item) => item.label === value);
            if (size) change({ width: size.width, height: size.height }, "");
          }}
        />
      </Section>
    </>
  );
}

function DesignSummary({ editor }: { editor: DesignEditor }) {
  const tokens = useMemo(() => readTokens(editor.design.screens), [editor.design.screens]);
  if (editor.design.screens.length === 0) return <p className="px-3.5 py-4 text-label leading-relaxed text-muted-foreground">Select something to change it.</p>;
  return (
    <>
      <Section title="Colors">
        <div className="space-y-1">
          {tokens.colors.slice(0, 10).map(([color, uses]) => (
            <div key={color} className="flex h-6 items-center gap-2 text-label">
              <span className="size-4 rounded-[5px] border border-edge-strong" style={{ background: color }} />
              <span className="flex-1 truncate font-mono text-caption">{color}</span>
              <span className="tnum text-faint">{uses}</span>
            </div>
          ))}
        </div>
      </Section>
      <Section title="Text sizes">
        <p className="tnum text-label leading-relaxed text-muted-foreground">{tokens.sizes.map(([size]) => size).join(", ") || "None set"}</p>
      </Section>
      <Section title="Spacing">
        <p className="tnum text-label leading-relaxed text-muted-foreground">{tokens.spacing.slice(0, 14).map(([size]) => size).join(", ") || "None set"}</p>
      </Section>
    </>
  );
}

function Code({ code }: { code: string }) {
  const [copied, setCopied] = useState(false);
  return (
    <div className="p-3.5">
      <button
        type="button"
        onClick={() => {
          void navigator.clipboard.writeText(code);
          setCopied(true);
          window.setTimeout(() => setCopied(false), 1200);
        }}
        className="btn-quiet mb-2.5 flex h-7 items-center gap-1.5 rounded-lg px-2.5 text-label"
      >
        {copied ? <Check size={12} /> : <Copy size={12} />}
        {copied ? "Copied" : "Copy"}
      </button>
      <pre className="overflow-x-auto font-mono text-caption leading-relaxed whitespace-pre-wrap text-muted-foreground select-text">{code}</pre>
    </div>
  );
}

const CODE_PROPERTIES = ["display", "flex-direction", "align-items", "justify-content", "gap", "grid-template-columns", "width", "height", "padding", "margin", "color", "background-color", "font-family", "font-size", "font-weight", "line-height", "letter-spacing", "text-align", "border", "border-radius", "box-shadow", "opacity"];
const PLAIN = new Set(["none", "normal", "0px", "auto", "rgba(0, 0, 0, 0)", "1", "start", "", "0px none"]);

function codeFor(element: HTMLElement): string {
  const style = element.ownerDocument.defaultView?.getComputedStyle(element);
  const css = CODE_PROPERTIES.map((name) => [name, style?.getPropertyValue(name) ?? ""] as const)
    .filter(([, value]) => !PLAIN.has(value) && !value.startsWith("0px none"))
    .map(([name, value]) => `${name}: ${toHex(value) ?? value};`)
    .join("\n");
  return `${css}\n\n${element.outerHTML}`;
}

export function Inspector({ editor }: { editor: DesignEditor }) {
  const [tab, setTab] = useState<"design" | "code">("design");
  const { element, screen } = editor;
  return (
    <aside aria-label="Properties" className="flex w-[260px] shrink-0 flex-col border-l border-edge bg-pane">
      <header className="flex h-10 shrink-0 items-center gap-3 border-b border-edge px-3.5 text-label">
        <span className="min-w-0 flex-1 truncate font-medium">{element ? layerName(element) : (screen?.name ?? "Design")}</span>
        {(["design", "code"] as const).map((id) => (
          <button key={id} type="button" aria-pressed={tab === id} onClick={() => setTab(id)} className={cn("capitalize", tab === id ? "text-foreground" : "text-faint hover:text-foreground")}>
            {id === "design" ? "Edit" : "Code"}
          </button>
        ))}
      </header>
      <div className="min-h-0 flex-1 overflow-y-auto">
        {tab === "code" ? (
          <Code code={element ? codeFor(element) : (screen?.html ?? editor.design.screens.map((item) => item.html).join("\n\n"))} />
        ) : element ? (
          <LayerInspector editor={editor} element={element} />
        ) : screen ? (
          <>
            <ScreenInspector editor={editor} />
            <DesignSummary editor={editor} />
          </>
        ) : (
          <DesignSummary editor={editor} />
        )}
      </div>
    </aside>
  );
}

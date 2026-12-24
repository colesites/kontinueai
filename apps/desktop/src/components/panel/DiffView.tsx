// One file's diff: coloured, stacked or side by side. You can leave a note on
// a line for the agent, and review findings show under the line they are about.

import { MessageSquarePlus, Plus, X } from "lucide-react";
import { Fragment, type ReactNode, useEffect, useMemo, useState } from "react";
import { addAnnotation, type KodeAnnotation, removeAnnotation, useAnnotations } from "@/lib/kode-annotations";
import { type CodeLine, parseDiff, toSplitRows } from "@/lib/diff";
import { highlightLines, type Token } from "@/lib/highlight";
import type { Finding } from "@/lib/kode-review";
import { cn } from "@/lib/utils";
import { FindingCard } from "./FindingCard";

const MAX_ROWS = 1500;

type Colours = Map<CodeLine, Token[]>;

/** Colours the old and new versions separately, so each reads as real code. */
function useColours(path: string, lines: ReturnType<typeof parseDiff>["lines"]): Colours {
  const [colours, setColours] = useState<Colours>(new Map());
  useEffect(() => {
    let live = true;
    const side = (skip: "add" | "del") => lines.filter((line): line is CodeLine => line.kind !== "hunk" && line.kind !== skip);
    const after = side("del");
    const before = side("add");
    void Promise.all([highlightLines(path, after.map((line) => line.text)), highlightLines(path, before.map((line) => line.text))])
      .then(([next, old]) => {
        if (!live) return;
        const map: Colours = new Map();
        before.forEach((line, index) => old?.[index] && line.kind === "del" && map.set(line, old[index]));
        after.forEach((line, index) => next?.[index] && map.set(line, next[index]));
        setColours(map);
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [path, lines]);
  return colours;
}

function Code({ line, colours }: { line: CodeLine; colours: Colours }) {
  const tokens = colours.get(line);
  if (!tokens) return line.text || " ";
  return (
    <span className="kode-shiki">
      {tokens.map((token, index) => (
        // biome-ignore lint/suspicious/noArrayIndexKey: tokens have no identity of their own
        <span key={index} style={token.style}>
          {token.text}
        </span>
      ))}
    </span>
  );
}

const tint = (kind: CodeLine["kind"] | "none") => (kind === "add" ? "bg-success/12" : kind === "del" ? "bg-danger/12" : kind === "none" ? "bg-hover/60" : "");
const gutter = "w-10 min-w-10 px-1.5 text-right align-top text-faint select-none";

type LineNote = Extract<KodeAnnotation, { kind: "text" }>;

const isOn = (note: KodeAnnotation, path: string, line: CodeLine): note is LineNote =>
  note.kind === "text" && note.at?.path === path && note.at.line === (line.newNo ?? line.oldNo) && note.at.removed === (line.newNo === null) && note.quote === line.text;

/** Write a note on a line, or change one that hasn't been sent yet. */
function NoteBox({ path, line, saved, onClose }: { path: string; line: CodeLine; saved?: LineNote; onClose: () => void }) {
  const [note, setNote] = useState(saved?.note ?? "");
  const no = line.newNo ?? line.oldNo ?? 0;
  const save = () => {
    if (!note.trim()) return;
    if (saved) removeAnnotation(saved.id);
    const removed = line.newNo === null;
    addAnnotation({ kind: "text", source: `File ${path}, ${removed ? "removed " : ""}line ${no}`, quote: line.text, note: note.trim(), at: { path, line: no, removed } });
    onClose();
  };
  return (
    <div className="sticky left-2 m-2 w-[min(36rem,calc(100cqw-1rem))] rounded-xl border border-edge-strong bg-raised p-2 font-sans">
      <textarea
        // biome-ignore lint/a11y/noAutofocus: opened by a click to write here
        autoFocus
        rows={2}
        value={note}
        onChange={(event) => setNote(event.target.value)}
        onKeyDown={(event) => {
          event.stopPropagation();
          if (event.key === "Escape") onClose();
          if (event.key === "Enter" && !event.shiftKey && !event.nativeEvent.isComposing) {
            event.preventDefault();
            save();
          }
        }}
        placeholder="Tell the agent what to change here"
        aria-label={`Note on line ${no}`}
        className="block w-full resize-none bg-transparent px-1.5 py-1 text-body leading-relaxed outline-none placeholder:text-faint"
      />
      <div className="mt-1 flex justify-end gap-1.5">
        <button type="button" onClick={onClose} className="h-7 rounded-lg px-2.5 text-label text-muted-foreground row-hover hover:text-foreground">
          Cancel
        </button>
        <button type="button" disabled={!note.trim()} onClick={save} className="btn-primary h-7 rounded-lg px-2.5 text-label font-medium disabled:opacity-40">
          {saved ? "Save" : "Add to message"}
        </button>
      </div>
    </div>
  );
}

/** A note that goes with your next message. */
function SavedNote({ note, onEdit }: { note: LineNote; onEdit: () => void }) {
  return (
    <div className="sticky left-2 m-2 flex w-[min(36rem,calc(100cqw-1rem))] items-start rounded-xl border border-edge-strong bg-raised font-sans">
      <button type="button" title="Edit this note" onClick={onEdit} className="flex min-w-0 flex-1 items-start gap-2 py-2 pl-3 text-left text-body leading-relaxed">
        <MessageSquarePlus size={13} strokeWidth={1.7} className="mt-1 shrink-0 text-muted-foreground" />
        <span className="min-w-0 whitespace-pre-wrap [overflow-wrap:anywhere]">{note.note}</span>
      </button>
      <button type="button" title="Remove this note" aria-label="Remove this note" onClick={() => removeAnnotation(note.id)} className="m-1.5 grid size-6 shrink-0 place-items-center rounded-md text-muted-foreground row-hover hover:text-foreground">
        <X size={13} />
      </button>
    </div>
  );
}

export function DiffView({ path, diff, split, findings = [], root }: { path: string; diff: string; split: boolean; findings?: Finding[]; root: string }) {
  const { lines, binary } = useMemo(() => parseDiff(diff), [diff]);
  const colours = useColours(path, lines);
  const [all, setAll] = useState(false);
  const [noting, setNoting] = useState<{ line: CodeLine; saved?: LineNote } | null>(null);
  const notes = useAnnotations();
  const rows = useMemo(() => (split ? toSplitRows(lines) : lines), [lines, split]);
  if (binary) return <p className="px-4 py-3 text-label text-muted-foreground">Binary file.</p>;
  if (lines.length === 0) return <p className="px-4 py-3 text-label text-muted-foreground">No text changed.</p>;

  const columns = split ? 4 : 3;
  const below = (line: CodeLine | null): ReactNode => {
    if (!line) return null;
    const found = line.newNo === null ? [] : findings.filter((finding) => finding.line === line.newNo);
    const left = notes.filter((note): note is LineNote => isOn(note, path, line));
    const writing = noting?.line === line ? noting : null;
    if (!writing && found.length === 0 && left.length === 0) return null;
    return (
      <tr>
        <td colSpan={columns} className="p-0 whitespace-normal">
          {found.map((finding) => (
            <div key={finding.id} className="sticky left-2 m-2 w-[min(42rem,calc(100cqw-1rem))] rounded-xl border border-edge-strong bg-raised font-sans">
              <FindingCard finding={finding} root={root} open />
            </div>
          ))}
          {left.map((note) => (note.id === writing?.saved?.id ? null : <SavedNote key={note.id} note={note} onEdit={() => setNoting({ line, saved: note })} />))}
          {writing ? <NoteBox key={writing.saved?.id ?? "new"} path={path} line={line} saved={writing.saved} onClose={() => setNoting(null)} /> : null}
        </td>
      </tr>
    );
  };
  const addNote = (line: CodeLine) => (
    <button
      type="button"
      title="Leave a note for the agent"
      aria-label={`Note on line ${line.newNo ?? line.oldNo}`}
      onClick={() => setNoting({ line })}
      className="btn-primary absolute top-0.5 -left-2 z-10 grid size-4 place-items-center rounded opacity-0 group-hover/line:opacity-100 focus-visible:opacity-100"
    >
      <Plus size={11} strokeWidth={2.4} />
    </button>
  );
  const cell = (line: CodeLine | null, side: "left" | "right") => (
    <>
      <td className={cn(gutter, tint(line?.kind ?? "none"))}>{(side === "left" ? line?.oldNo : line?.newNo) ?? ""}</td>
      <td className={cn("relative w-1/2 pr-3 pl-2 align-top break-all whitespace-pre-wrap", side === "left" && "border-r border-edge", tint(line?.kind ?? "none"))}>
        {line ? (
          <>
            {side === "right" || line.kind === "del" ? addNote(line) : null}
            <Code line={line} colours={colours} />
          </>
        ) : null}
      </td>
    </>
  );

  return (
    <div className="overflow-x-auto pb-1 font-mono text-label leading-[1.6] select-text" data-annotate-source={`File ${path}`}>
      <table className={cn("w-full border-collapse", split && "table-fixed")}>
        {split ? (
          <colgroup>
            <col className="w-10" />
            <col />
            <col className="w-10" />
            <col />
          </colgroup>
        ) : null}
        <tbody>
          {(all ? rows : rows.slice(0, MAX_ROWS)).map((row, index) =>
            row.kind === "hunk" ? (
              // biome-ignore lint/suspicious/noArrayIndexKey: rows never move within one diff
              <tr key={index} className="text-faint select-none">
                <td colSpan={columns} className={cn("truncate px-3 py-1 text-caption", index > 0 && "border-t border-edge")}>
                  {row.text || `Line ${row.start}`}
                </td>
              </tr>
            ) : row.kind === "pair" ? (
              // biome-ignore lint/suspicious/noArrayIndexKey: rows never move within one diff
              <Fragment key={index}>
                <tr className="group/line">
                  {cell(row.left, "left")}
                  {cell(row.right, "right")}
                </tr>
                {row.left?.kind === "del" ? below(row.left) : null}
                {below(row.right)}
              </Fragment>
            ) : (
              // biome-ignore lint/suspicious/noArrayIndexKey: rows never move within one diff
              <Fragment key={index}>
                <tr className={cn("group/line", tint(row.kind))}>
                  <td className={gutter}>{row.oldNo ?? ""}</td>
                  <td className={gutter}>{row.newNo ?? ""}</td>
                  <td className="relative w-full pr-4 pl-2 whitespace-pre">
                    {addNote(row)}
                    <Code line={row} colours={colours} />
                  </td>
                </tr>
                {below(row)}
              </Fragment>
            ),
          )}
        </tbody>
      </table>
      {rows.length > MAX_ROWS && !all ? (
        <button type="button" onClick={() => setAll(true)} className="m-2 h-7 rounded-lg px-2.5 font-sans text-label text-muted-foreground row-hover hover:text-foreground">
          Show {rows.length - MAX_ROWS} more lines
        </button>
      ) : null}
    </div>
  );
}

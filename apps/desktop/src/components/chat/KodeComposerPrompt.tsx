import { Check, ChevronRight } from "lucide-react";
import { canRemember } from "@/lib/kode-permissions";
import { MessageResponse } from "@/components/ai-elements/message";
import { type ReactNode, useEffect, useRef, useState } from "react";
import type { KodeToolStep } from "@/lib/kode-agent";
import { useKodeWorkspace } from "@/lib/kode-workspace";
import { cn, isOnScreen } from "@/lib/utils";

type OptionItem = { value: string; label: string; description?: string };
type QuestionItem = {
  question: string;
  kind?: string;
  options?: OptionItem[];
  placeholder?: string;
};

function asOptions(raw: unknown): OptionItem[] {
  if (!Array.isArray(raw)) return [];
  const items: OptionItem[] = [];
  for (const item of raw) {
    if (!item || typeof item !== "object") continue;
    const record = item as Record<string, unknown>;
    const label = typeof record.label === "string" ? record.label : typeof record.value === "string" ? record.value : "";
    if (!label) continue;
    items.push({
      value: typeof record.value === "string" ? record.value : label,
      label,
      description: typeof record.description === "string" ? record.description : undefined,
    });
  }
  return items;
}

function asQuestions(raw: unknown): QuestionItem[] {
  if (!Array.isArray(raw)) return [];
  const items: QuestionItem[] = [];
  for (const item of raw) {
    if (!item || typeof item !== "object") continue;
    const record = item as Record<string, unknown>;
    if (typeof record.question !== "string" || !record.question.trim()) continue;
    items.push({
      question: record.question,
      kind: typeof record.kind === "string" ? record.kind : undefined,
      options: asOptions(record.options),
      placeholder: typeof record.placeholder === "string" ? record.placeholder : undefined,
    });
  }
  return items;
}

const primary = "btn-primary flex h-7 shrink-0 items-center rounded-lg px-3 text-label font-medium disabled:opacity-50";
const secondary = "btn-quiet flex h-7 shrink-0 items-center gap-1.5 rounded-lg px-3 text-label font-medium";
const text = "flex h-7 shrink-0 items-center rounded-lg px-2.5 text-label text-muted-foreground row-hover hover:text-foreground";
const field = "h-8 min-w-0 flex-1 rounded-lg border border-edge-strong bg-pane px-3 text-body outline-none placeholder:text-faint focus:border-ring";

export function KodeComposerPrompt({
  step,
  onApprove,
  onReject,
  onOptions,
  onApproveAll,
  onAlwaysAllow,
}: {
  step: KodeToolStep;
  onApprove: (id: string) => void;
  onReject: (id: string, note?: string) => void;
  onOptions: (id: string, values: string[]) => void;
  onApproveAll?: (id: string) => void;
  /** "Always allow" this command's prefix in this project (kode-permissions.ts). */
  onAlwaysAllow?: (id: string, prefix: string) => void;
}) {
  if (step.state === "pending-approval") {
    return (
      <ApprovalPrompt
        step={step}
        onApprove={onApprove}
        onReject={onReject}
        onApproveAll={onApproveAll}
        onAlwaysAllow={onAlwaysAllow}
      />
    );
  }

  if (step.state !== "pending-options") return null;

  const form = asQuestions(step.args.questions);
  if (form.length > 1) {
    return <FormPrompt stepId={step.id} questions={form} onOptions={onOptions} />;
  }

  const question = typeof step.args.question === "string" ? step.args.question : step.description;
  const options = asOptions(step.args.options);
  const kind = typeof step.args.kind === "string" ? step.args.kind : "";
  const multiple = Boolean(step.args.multiple) || kind === "multi";
  const placeholder = typeof step.args.placeholder === "string" ? step.args.placeholder : "Type your answer";
  const textOnly = kind === "text" || (options.length === 0 && kind !== "confirm");
  const confirm = kind === "confirm" || (options.length === 0 && kind === "confirm");

  if (confirm) {
    return (
      <PromptShell question={question}>
        <button type="button" onClick={() => onOptions(step.id, ["no"])} className={text}>
          No
        </button>
        <button type="button" onClick={() => onOptions(step.id, ["yes"])} className={primary}>
          Yes
        </button>
      </PromptShell>
    );
  }

  if (textOnly) {
    return <TextPrompt stepId={step.id} question={question} placeholder={placeholder} onOptions={onOptions} />;
  }

  return (
    <ChoicePrompt
      stepId={step.id}
      question={question}
      options={options}
      multiple={multiple}
      onOptions={onOptions}
    />
  );
}

/** Tools whose approval can be given once for the whole chat. */
export const CHAT_APPROVABLE_TOOLS = new Set(["edit_file", "write_file"]);

/** What an edit would change: removed lines, then added lines. */
function EditPreview({ step }: { step: KodeToolStep }) {
  const read = (key: string) => (typeof step.args[key] === "string" ? (step.args[key] as string).split("\n") : []);
  const removed = read("old_string");
  const added = removed.length ? read("new_string") : read("content").slice(0, 200);
  const lines = [...removed.map((line) => ({ sign: "-", line })), ...added.map((line) => ({ sign: "+", line }))];
  if (!lines.length) return null;
  return (
    <pre className="max-h-52 overflow-auto rounded-xl border border-edge py-2 font-mono text-label leading-5">
      {lines.map(({ sign, line }, index) => (
        <div key={index} className={sign === "+" ? "bg-success/10 px-3" : "bg-danger/10 px-3"}>
          <span className={sign === "+" ? "text-success" : "text-danger"}>{sign}</span> {line || " "}
        </div>
      ))}
    </pre>
  );
}

/** What the agent wants to do in one line, opened for the rest, and the answers. */
function ApprovalPrompt({
  step,
  onApprove,
  onReject,
  onApproveAll,
  onAlwaysAllow,
}: {
  step: KodeToolStep;
  onApprove: (id: string) => void;
  onReject: (id: string, note?: string) => void;
  onApproveAll?: (id: string) => void;
  onAlwaysAllow?: (id: string, prefix: string) => void;
}) {
  const command = typeof step.args.command === "string" ? step.args.command.trim() : "";
  const prefix = onAlwaysAllow ? canRemember(step.name, step.args) : null;
  const path = typeof step.args.path === "string" ? step.args.path : "";
  const fileName = path.split(/[\\/]/).pop() || path;
  const isEdit = step.name === "edit_file";
  const isWrite = step.name === "write_file";
  const [open, setOpen] = useState(false);
  const [denying, setDenying] = useState(false);
  const [note, setNote] = useState("");
  const title = command ? "Run this command?" : isEdit ? `Edit ${fileName}?` : isWrite ? `Create ${fileName}?` : "Allow this?";
  const line = command ? command.split("\n")[0] : path || step.description;
  const hasMore = isEdit || isWrite || command.includes("\n") || command.length > 60;

  return (
    <div className="flex min-w-0 flex-1 flex-col gap-2.5">
      <div className="flex min-w-0 items-baseline gap-2">
        <span className="shrink-0 text-body font-medium">{title}</span>
        {command && step.description && step.description !== command ? <span className="truncate text-label text-muted-foreground">{step.description}</span> : null}
      </div>

      <button type="button" disabled={!hasMore} aria-expanded={hasMore ? open : undefined} onClick={() => setOpen((current) => !current)} className="flex min-w-0 items-center gap-2 text-left font-mono text-label text-muted-foreground enabled:hover:text-foreground">
        {hasMore ? <ChevronRight size={12} className={cn("shrink-0 text-faint transition-transform", open && "rotate-90")} /> : null}
        <span className="truncate">{line}</span>
      </button>
      {open ? command ? <pre className="max-h-40 overflow-auto rounded-xl border border-edge px-3 py-2 font-mono text-label leading-5 whitespace-pre-wrap">{command}</pre> : <EditPreview step={step} /> : null}

      {denying ? (
        <form
          className="flex items-center gap-1.5"
          onSubmit={(event) => {
            event.preventDefault();
            onReject(step.id, note);
          }}
        >
          <input
            // biome-ignore lint/a11y/noAutofocus: opened by a click to type the reason
            autoFocus
            value={note}
            onChange={(event) => setNote(event.target.value)}
            onKeyDown={(event) => {
              if (event.key !== "Escape") return;
              event.stopPropagation();
              setDenying(false);
            }}
            aria-label="What to do instead"
            placeholder="What should it do instead? (optional)"
            className={field}
          />
          <button type="button" onClick={() => setDenying(false)} className={text}>
            Back
          </button>
          <button type="submit" className={primary}>
            Deny
          </button>
        </form>
      ) : (
        <div className="flex flex-wrap items-center gap-1.5">
          <button type="button" onClick={() => onApprove(step.id)} className={primary}>
            Allow
          </button>
          {onApproveAll && CHAT_APPROVABLE_TOOLS.has(step.name) ? (
            <button type="button" onClick={() => onApproveAll(step.id)} className={secondary} title="Don't ask again for file edits in this thread">
              Allow every edit in this thread
            </button>
          ) : null}
          {prefix ? (
            <button type="button" onClick={() => onAlwaysAllow?.(step.id, prefix)} className={secondary} title={`Commands that start with "${prefix}" run in this project without asking. Change it in Settings, Personalization.`}>
              Always allow <code className="font-mono font-normal text-muted-foreground">{prefix}</code>
            </button>
          ) : null}
          <button type="button" onClick={() => setDenying(true)} className={text}>
            Deny
          </button>
        </div>
      )}
    </div>
  );
}

function QuestionText({ text: question }: { text: string }) {
  // Questions often name code (`addTodo`): render inline Markdown.
  return (
    <div className="text-body leading-snug font-medium [&_p]:m-0 [&_p]:leading-snug">
      <MessageResponse>{question}</MessageResponse>
    </div>
  );
}

function PromptShell({ question, children }: { question: string; children: ReactNode }) {
  return (
    <div className="flex min-w-0 flex-1 flex-col gap-2.5">
      <QuestionText text={question} />
      <div className="flex flex-wrap items-center gap-1.5">{children}</div>
    </div>
  );
}

function TextPrompt({ stepId, question, placeholder, onOptions }: { stepId: string; question: string; placeholder: string; onOptions: (id: string, values: string[]) => void }) {
  const [value, setValue] = useState("");
  return (
    <PromptShell question={question}>
      <form
        className="flex w-full items-center gap-1.5"
        onSubmit={(event) => {
          event.preventDefault();
          if (value.trim()) onOptions(stepId, [value.trim()]);
        }}
      >
        <input value={value} onChange={(event) => setValue(event.target.value)} aria-label="Your answer" placeholder={placeholder} className={field} />
        <button type="submit" disabled={!value.trim()} className={primary}>
          Send
        </button>
      </form>
    </PromptShell>
  );
}

/** One numbered answer; the number key picks it too. */
function Choice({ option, index, selected, onClick }: { option: OptionItem; index: number; selected: boolean; onClick: () => void }) {
  return (
    <button type="button" aria-pressed={selected} onClick={onClick} className={cn("flex w-full items-start gap-3 rounded-lg px-2.5 py-1.5 text-left", selected ? "bg-selected" : "row-hover")}>
      <span className="tnum grid h-5 w-3 shrink-0 place-items-center text-label text-faint">{selected ? <Check size={12} className="text-foreground" /> : index + 1}</span>
      <span className="min-w-0 flex-1 text-body">
        {option.label}
        {option.description ? <span className="block text-label leading-snug text-muted-foreground">{option.description}</span> : null}
      </span>
    </button>
  );
}

function ChoicePrompt({ stepId, question, options, multiple, onOptions }: { stepId: string; question: string; options: OptionItem[]; multiple: boolean; onOptions: (id: string, values: string[]) => void }) {
  const [picked, setPicked] = useState<string[]>([]);
  const [other, setOther] = useState("");

  const submit = (values: string[]) => {
    const next = other.trim() ? [...values, other.trim()] : values;
    if (next.length > 0) onOptions(stepId, next);
  };
  const pick = (option: OptionItem) => {
    if (multiple) return setPicked((current) => (current.includes(option.value) ? current.filter((value) => value !== option.value) : [...current, option.value]));
    setPicked([option.value]);
    if (!other.trim()) onOptions(stepId, [option.value]);
  };

  // Only the thread you're looking at: others can ask in the background, or
  // behind a file in the same pane.
  const { inFront } = useKodeWorkspace();
  const list = useRef<HTMLDivElement>(null);
  const pickRef = useRef(pick);
  pickRef.current = pick;
  useEffect(() => {
    if (!inFront) return;
    const onKey = (event: KeyboardEvent) => {
      if (!isOnScreen(list.current)) return;
      if (event.metaKey || event.ctrlKey || event.altKey || !/^[1-9]$/.test(event.key)) return;
      // A number typed into a message that already has text belongs to it.
      const target = event.target as HTMLElement | null;
      if (target?.matches("input, select, .monaco-editor *, .xterm *") || target?.isContentEditable || (target instanceof HTMLTextAreaElement && target.value)) return;
      const option = options[Number(event.key) - 1];
      if (!option) return;
      event.preventDefault();
      pickRef.current(option);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [options, inFront]);

  return (
    <PromptShell question={question}>
      <div ref={list} className="-mx-2.5 w-[calc(100%+1.25rem)]">
        {options.map((option, index) => (
          <Choice key={option.value} option={option} index={index} selected={picked.includes(option.value)} onClick={() => pick(option)} />
        ))}
      </div>
      <input
        value={other}
        onChange={(event) => setOther(event.target.value)}
        onKeyDown={(event) => {
          if (event.key === "Enter" && other.trim()) submit(picked);
        }}
        aria-label="Another answer"
        placeholder="Something else"
        className={field}
      />
      {multiple || other.trim() ? (
        <button type="button" onClick={() => submit(picked)} disabled={picked.length === 0 && !other.trim()} className={primary}>
          Continue
        </button>
      ) : null}
    </PromptShell>
  );
}

function FormPrompt({ stepId, questions, onOptions }: { stepId: string; questions: QuestionItem[]; onOptions: (id: string, values: string[]) => void }) {
  const [answers, setAnswers] = useState<Record<number, string>>({});
  const answer = (index: number, value: string) => setAnswers((current) => ({ ...current, [index]: value }));
  const values = questions.map((_, index) => answers[index]?.trim() ?? "").filter(Boolean);

  return (
    <div className="flex min-w-0 flex-1 flex-col gap-4">
      {questions.map((item, index) => (
        <div key={item.question} className="space-y-1.5">
          <QuestionText text={item.question} />
          {item.options?.length && item.kind !== "text" ? (
            <div className="-mx-2.5">
              {item.options.map((option, at) => (
                <Choice key={option.value} option={option} index={at} selected={answers[index] === option.value} onClick={() => answer(index, option.value)} />
              ))}
            </div>
          ) : (
            <input value={answers[index] ?? ""} onChange={(event) => answer(index, event.target.value)} aria-label={item.question} placeholder={item.placeholder ?? "Your answer"} className={cn(field, "w-full")} />
          )}
        </div>
      ))}
      <button type="button" disabled={values.length === 0} onClick={() => onOptions(stepId, values)} className={cn(primary, "self-start")}>
        Continue
      </button>
    </div>
  );
}

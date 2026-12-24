// Answer an agent's question from the sidebar, without leaving what you are
// doing: allow or deny a command, or pick one of its options.

import { useKodeAgentRuntime } from "@/lib/kode-agent-runtime";
import type { KodeToolStep } from "@/lib/kode-agent";
import { cn } from "@/lib/utils";

type OptionItem = { value: string; label: string; description?: string };

const choice = "flex h-6 min-w-0 items-center justify-center rounded-md px-2 text-label transition-colors";

export function pendingQuestion(step: KodeToolStep): string {
  return step.state === "pending-options" && typeof step.args.question === "string" ? step.args.question : step.description;
}

export function PendingAnswer({ step, onOpen }: { step: KodeToolStep; /** Opens the thread, for questions that need more room. */ onOpen: () => void }) {
  const { resolveApproval, resolveOptions } = useKodeAgentRuntime();

  if (step.state === "pending-options") {
    const options = Array.isArray(step.args.options) ? (step.args.options as OptionItem[]) : [];
    // Several answers, or more than fit here: answer in the thread.
    if (step.args.multiple || options.length === 0 || options.length > 3) {
      return (
        <button type="button" onClick={onOpen} className={cn(choice, "btn-quiet w-full")}>
          Answer in the thread
        </button>
      );
    }
    return (
      <div className="flex flex-col gap-1">
        {options.map((option) => (
          <button
            key={option.value}
            type="button"
            title={option.description}
            onClick={() => resolveOptions(step.id, [option.value])}
            className={cn(choice, "btn-quiet justify-start")}
          >
            <span className="truncate">{option.label}</span>
          </button>
        ))}
      </div>
    );
  }

  return (
    <div className="grid grid-cols-2 gap-1.5">
      <button type="button" onClick={() => resolveApproval(step.id, false)} className={cn(choice, "btn-quiet")}>
        Deny
      </button>
      <button type="button" onClick={() => resolveApproval(step.id, true)} className={cn(choice, "btn-primary font-medium")}>
        Allow
      </button>
    </div>
  );
}

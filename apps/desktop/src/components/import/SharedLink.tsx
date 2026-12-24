// Import, From a link: paste what ChatGPT, Claude and the others give you when
// you share a chat. It opens right away in Chat and fills in as it arrives.

import { useAction, useMutation } from "convex/react";
import { Link2, Loader2 } from "lucide-react";
import { useState } from "react";
import { ModelSelectorLogo } from "@/components/chat/ModelPickerPopover";
import { api } from "@/lib/convex-api";
import { checkShareUrl, PROVIDER_LABEL, providerFor, startSharedImport } from "@/lib/home-import";

const KNOWN: { id: string; logo: string }[] = [
  { id: "chatgpt", logo: "openai" },
  { id: "claude", logo: "anthropic" },
  { id: "gemini", logo: "google" },
  { id: "grok", logo: "xai" },
  { id: "perplexity", logo: "perplexity" },
  { id: "deepseek", logo: "deepseek" },
];

export function SharedLink({ onStarted }: { onStarted: (chatId: string) => void }) {
  const createChat = useMutation(api.chats.createChat);
  const appendImported = useMutation(api.chats.appendImportedMessagesToChat);
  const appendFailure = useMutation(api.chats.appendImportFailureMessageToChat);
  const importViaFirecrawl = useAction(api.firecrawl.importIntoChat);
  const [value, setValue] = useState("");
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const checked = value.trim() ? checkShareUrl(value) : null;
  const provider = checked && "url" in checked ? providerFor(checked.url) : null;
  const logo = KNOWN.find((item) => item.id === provider)?.logo;

  const submit = async () => {
    const result = checkShareUrl(value);
    if ("error" in result) return setProblem(result.error);
    setBusy(true);
    setProblem(null);
    try {
      const { chatId } = await startSharedImport(result.url, { createChat, importViaFirecrawl, appendImported, appendFailure });
      onStarted(chatId);
    } catch (error) {
      const data = (error as { data?: { message?: string } } | null)?.data;
      setProblem(data?.message ?? (error instanceof Error ? error.message : "The import couldn't start."));
      setBusy(false);
    }
  };

  return (
    <div className="min-h-0 flex-1 overflow-y-auto px-5 pt-1 pb-5">
      <form
        onSubmit={(event) => {
          event.preventDefault();
          void submit();
        }}
        className="flex h-11 items-center gap-2.5 rounded-xl border border-edge-strong pr-1.5 pl-3.5 focus-within:border-ring"
      >
        {logo ? <ModelSelectorLogo provider={logo} className="size-4 shrink-0" /> : <Link2 size={15} className="shrink-0 text-muted-foreground" />}
        <input
          // biome-ignore lint/a11y/noAutofocus: this side of the window exists to take the link
          autoFocus
          value={value}
          onChange={(event) => {
            setValue(event.target.value);
            setProblem(null);
          }}
          aria-label="Shared chat link"
          placeholder="Paste a shared link, like chatgpt.com/share/…"
          className="min-w-0 flex-1 bg-transparent text-body outline-none placeholder:text-faint"
        />
        <button type="submit" disabled={busy || !value.trim()} className="btn-primary flex h-8 shrink-0 items-center gap-1.5 rounded-lg px-3 text-label font-medium disabled:opacity-40">
          {busy ? <Loader2 size={13} className="animate-spin" /> : null}
          Import
        </button>
      </form>
      <p aria-live="polite" className="min-h-5 px-1 pt-1.5 text-label">
        {problem ? <span className="text-danger">{problem}</span> : null}
      </p>

      <p className="px-1 pt-1 text-label text-muted-foreground">In the chat you want to bring over, choose Share and copy the link it gives you. It opens in Chat, where you can carry on with any model.</p>
      <ul className="mt-4 grid grid-cols-3 gap-2">
        {KNOWN.map(({ id, logo }) => (
          <li key={id} className="flex h-10 items-center gap-2.5 rounded-xl border border-edge px-3 text-body">
            <ModelSelectorLogo provider={logo} className="size-4 shrink-0" />
            {PROVIDER_LABEL[id]}
          </li>
        ))}
      </ul>
      <p className="px-1 pt-3 text-label text-faint">Copilot, Qwen, Kimi, Meta AI, T3 Chat and Manus links work too.</p>
    </div>
  );
}

// Catches a crash inside one view (a chat, Canvas, Tasks, Settings…) so the
// rest of the app keeps working: the sidebar stays usable, switching to another
// chat or tab clears it, and "Try again" re-renders the view.

import React, { useState } from "react";
import { describeError } from "@/lib/describe-error";

export function ErrorPanel({ error, onRetry }: { error: unknown; onRetry?: () => void }) {
  const { title, detail, full } = describeError(error);
  const [copied, setCopied] = useState(false);

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(full);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1500);
    } catch {
      // Clipboard can be unavailable; the details are still selectable below.
    }
  };

  return (
    <div role="alert" className="grid h-full min-h-0 w-full flex-1 place-items-center p-8">
      <section className="w-full max-w-md">
        <h2 className="text-lead font-semibold">{title}</h2>
        <p className="mt-1.5 text-body break-words text-muted-foreground">{detail}</p>
        <div className="mt-5 flex flex-wrap gap-2">
          {onRetry ? (
            <button type="button" onClick={onRetry} className="btn-primary h-8 rounded-lg px-3 text-label font-medium">
              Try again
            </button>
          ) : null}
          <button type="button" onClick={copy} className="btn-quiet h-8 rounded-lg px-3 text-label font-medium">
            {copied ? "Copied" : "Copy details"}
          </button>
        </div>
        <details className="mt-5">
          <summary className="w-fit text-label text-muted-foreground hover:text-foreground">Details</summary>
          <pre className="mt-2 max-h-48 overflow-auto rounded-xl border border-edge p-3 font-mono text-caption whitespace-pre-wrap text-muted-foreground">{full}</pre>
          <p className="mt-2 text-label text-muted-foreground">If it keeps happening, send these to support@kontinueai.com.</p>
        </details>
      </section>
    </div>
  );
}

type Props = {
  /** When this changes (another chat or tab), the error clears. */
  resetKey: string;
  /** Short name for logs. */
  name: string;
  children: React.ReactNode;
};

export class ViewErrorBoundary extends React.Component<Props, { error: unknown | null }> {
  state: { error: unknown | null } = { error: null };

  static getDerivedStateFromError(error: unknown) {
    return { error };
  }

  componentDidCatch(error: unknown) {
    console.error(`[view:${this.props.name}] crashed`, error);
  }

  componentDidUpdate(prev: Props) {
    if (prev.resetKey !== this.props.resetKey && this.state.error !== null) this.setState({ error: null });
  }

  render() {
    if (this.state.error !== null) {
      return <ErrorPanel error={this.state.error} onRetry={() => this.setState({ error: null })} />;
    }
    return this.props.children;
  }
}

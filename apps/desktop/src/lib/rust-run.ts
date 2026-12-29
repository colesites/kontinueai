// Work that runs in Rust for this window (src-tauri/src/session.rs): it reports
// through one channel, asks what only the window can answer, and can be stopped.

import { Channel, invoke } from "@tauri-apps/api/core";

/** What a run sends besides its own events. */
type Asked = { type: "ask"; callId: number };

const errorText = (error: unknown) => (error instanceof Error ? error.message : String(error));

/**
 * Start `command` and follow it. `onEvent` returns true for the event that ends
 * the run; `answer` replies to its questions (throwing tells it why not).
 */
export async function followRun<E extends { type: string }>(
  command: string,
  args: (runId: string) => Record<string, unknown>,
  options: {
    onEvent: (event: Exclude<E, Asked>) => boolean | undefined;
    answer: (question: Extract<E, Asked>) => Promise<unknown>;
    signal?: AbortSignal;
  },
): Promise<void> {
  const { signal } = options;
  const runId = crypto.randomUUID();
  const reply = async (question: Extract<E, Asked>) => {
    const answered = await options.answer(question).then(
      (value) => ({ value: value ?? null, error: null }),
      (error) => ({ value: null, error: errorText(error) }),
    );
    await invoke("run_answer", { runId, callId: question.callId, ...answered });
  };
  const stop = () => void invoke("run_stop", { runId });
  signal?.addEventListener("abort", stop, { once: true });
  let ended = false;
  try {
    await new Promise<void>((resolve, reject) => {
      const events = new Channel<E>();
      events.onmessage = (event) => {
        if (ended) return;
        try {
          if (event.type === "ask") void reply(event as Extract<E, Asked>);
          else if (options.onEvent(event as Exclude<E, Asked>)) {
            ended = true;
            resolve();
          }
        } catch (error) {
          // Thrown for a run that failed, or by a listener: nobody follows it now.
          ended = true;
          stop();
          reject(error);
        }
      };
      invoke(command, { ...args(runId), onEvent: events }).catch((error) => reject(new Error(errorText(error))));
    });
  } finally {
    signal?.removeEventListener("abort", stop);
  }
}

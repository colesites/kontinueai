// Sending a message into a turn that is still running ("Send now").
//
// Claude Code and Kode's own agent read it at their next step and carry on
// with both. Other agents take one message per turn: their turn hands over
// when the current step ends, and the next one picks the work back up.

import type { StagedAttachment } from "@/components/chat/ChatInput";
import type { KodeAnnotation } from "@/lib/kode-annotations";
import { createRunSlot } from "@/lib/kode-run-state";

export type SteerMessage = {
  /** A UUID: Claude Code reports back on it. */
  id: string;
  text: string;
  attachments?: StagedAttachment[];
  annotations: KodeAnnotation[];
};

export type RunSteer = {
  modelId: string;
  /** Hand a message to the running turn. */
  send: (message: SteerMessage) => void;
  /** End the turn once its current step is done. */
  handOver: () => void;
};

/** Running turns by chat id (or the draft key). */
export const runSteers = new Map<string, RunSteer>();

/** Messages sent into a turn that it hasn't read yet, by chat. */
export const steeringSlot = createRunSlot<Record<string, SteerMessage[]>>({});

export function addSteering(chat: string, message: SteerMessage) {
  steeringSlot.set((current) => ({ ...current, [chat]: [...(current[chat] ?? []), message] }));
}

/** Remove and return the messages picked by `ids` (all of them without). */
export function takeSteering(chat: string, ids?: string[]): SteerMessage[] {
  const waiting = steeringSlot.get()[chat] ?? [];
  const taken = ids ? waiting.filter((message) => ids.includes(message.id)) : waiting;
  if (taken.length) steeringSlot.set((current) => ({ ...current, [chat]: waiting.filter((message) => !taken.includes(message)) }));
  return taken;
}

/** Chats whose last turn handed over before it was finished. */
const handedOver = new Set<string>();
export const markHandedOver = (chat: string) => void handedOver.add(chat);
export const takeHandedOver = (chat: string) => handedOver.delete(chat);

export const HAND_OVER_NOTE =
  "(The user sent this while you were still working on their previous request, which isn't finished. Follow it, then carry on with what is left of the earlier work unless it says otherwise.)";
export const MID_TURN_NOTE =
  "(The user sent this while you are working. Take it into account from here on and carry on with the current work unless it says otherwise.)";

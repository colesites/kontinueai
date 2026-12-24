// Ask before something that can't be undone, and wait for the answer. Use this
// and never window.confirm: in the app that one returns at once, always "yes".

export type Question = {
  title: string;
  body?: string;
  /** The button that goes ahead. */
  action: string;
  danger?: boolean;
  /** A better way to go ahead, offered first ("Save"). Resolving false is a "no": what you were leaving stays open. */
  first?: { action: string; run: () => Promise<boolean> };
};

type Asked = Question & { answer: (yes: boolean) => void };

let asked: Asked | null = null;
const listeners = new Set<() => void>();
const changed = () => {
  for (const listener of listeners) listener();
};

export function confirm(question: Question): Promise<boolean> {
  asked?.answer(false);
  return new Promise((resolve) => {
    const next: Asked = {
      ...question,
      answer: (yes) => {
        if (asked === next) asked = null;
        resolve(yes);
        changed();
      },
    };
    asked = next;
    changed();
  });
}

export const getQuestion = () => asked;
export const onQuestion = (listener: () => void) => {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
};

// A file opened to work in (a new one, Enter in the tree, Go to file) takes the
// cursor. A single click only previews it, so the list keeps the keyboard.

let wanted: string | null = null;
const listeners = new Set<() => void>();

export function focusFileTab(tab: string) {
  wanted = tab;
  // After a closing dialog has handed focus back.
  window.setTimeout(() => {
    for (const listener of listeners) listener();
  }, 30);
}

/** Runs `focus` when this tab is asked for, now or once its editor is ready. */
export function onFileFocus(tab: string, focus: () => void): () => void {
  const check = () => {
    if (wanted !== tab) return;
    wanted = null;
    focus();
  };
  check();
  listeners.add(check);
  return () => {
    listeners.delete(check);
  };
}

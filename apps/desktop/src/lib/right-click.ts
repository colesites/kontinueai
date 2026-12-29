// macOS selects the word nearest to a right click, and while a message box has
// the cursor it does so for clicks anywhere: right-clicking the file tree
// highlighted text in the box. Outside of text you can read or write, a right
// click leaves the selection as it was.

const TEXT = "input, textarea, [contenteditable='true'], .monaco-editor, .xterm, .prose, .user-bubble, .message-content, .select-text, [data-annotate-source], pre";

type Saved = { field: HTMLInputElement | HTMLTextAreaElement; start: number; end: number; direction: "forward" | "backward" | "none" } | { ranges: Range[] };

function save(): Saved {
  const field = document.activeElement;
  if ((field instanceof HTMLTextAreaElement || field instanceof HTMLInputElement) && field.selectionStart !== null) {
    return { field, start: field.selectionStart, end: field.selectionEnd ?? field.selectionStart, direction: field.selectionDirection ?? "none" };
  }
  const selection = document.getSelection();
  return { ranges: Array.from({ length: selection?.rangeCount ?? 0 }, (_, index) => (selection as Selection).getRangeAt(index).cloneRange()) };
}

function restore(saved: Saved) {
  const selection = document.getSelection();
  // First, always: a field keeps reporting its old caret after the page's
  // selection has moved to the clicked word.
  selection?.removeAllRanges();
  if ("field" in saved) {
    saved.field.setSelectionRange(saved.start, saved.end, saved.direction);
    return;
  }
  for (const range of saved.ranges) selection?.addRange(range);
}

export function installRightClick() {
  let saved: Saved | null = null;
  window.addEventListener(
    "mousedown",
    (event) => {
      const menu = event.button === 2 || (event.button === 0 && event.ctrlKey);
      saved = menu && !(event.target instanceof Element && event.target.closest(TEXT)) ? save() : null;
    },
    { capture: true },
  );
  // The word is selected before this event is sent, and nothing is painted in between.
  window.addEventListener(
    "contextmenu",
    () => {
      if (saved) restore(saved);
      saved = null;
    },
    { capture: true },
  );
}

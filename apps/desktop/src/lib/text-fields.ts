// How text fields behave across the app.
//
// ⌘A / Ctrl+A selects the whole field here rather than leaving it to the menu
// bar, where the key can go to another webview in the window. Autocorrect,
// capitals and spelling marks stay off: messages are full of names, paths and
// commands. (macOS's own corrections are also off, in macos_webview.rs.)

type Field = HTMLInputElement | HTMLTextAreaElement;

const NOT_TEXT = new Set(["button", "checkbox", "color", "file", "image", "radio", "range", "reset", "submit"]);

function textField(target: EventTarget | null): Field | null {
  if (!(target instanceof Element) || target.closest(".monaco-editor, .xterm")) return null;
  if (target instanceof HTMLTextAreaElement) return target;
  return target instanceof HTMLInputElement && !NOT_TEXT.has(target.type) ? target : null;
}

export function isSelectAll(event: Pick<KeyboardEvent, "key" | "metaKey" | "ctrlKey" | "altKey" | "shiftKey">, mac: boolean) {
  const mod = mac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
  return mod && !event.altKey && !event.shiftKey && event.key.toLowerCase() === "a";
}

export function installTextFields() {
  const mac = /Mac/.test(navigator.userAgent);
  window.addEventListener(
    "keydown",
    (event) => {
      if (event.isComposing || !isSelectAll(event, mac)) return;
      const field = textField(event.target);
      if (!field) return;
      event.preventDefault();
      field.select();
    },
    { capture: true },
  );
  document.addEventListener("focusin", (event) => {
    const field = textField(event.target);
    if (!field) return;
    for (const name of ["autocorrect", "autocapitalize"]) {
      if (!field.hasAttribute(name)) field.setAttribute(name, "off");
    }
    if (!field.hasAttribute("spellcheck")) field.setAttribute("spellcheck", "false");
  });
}

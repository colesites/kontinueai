// Files dragged in from outside the app. Wherever they are let go, they go to
// the message box in front. Without this, a drop that just misses the box makes
// the webview open the file itself, in place of the whole app.

type Box = {
  /** False while this box isn't on screen. */
  ready: () => boolean;
  hover: (over: boolean) => void;
  drop: (files: File[]) => void;
};

const boxes = new Set<Box>();

/** Newest first: a dialog's box comes before the one behind it. */
const front = () => [...boxes].reverse().find((box) => box.ready());

export function onFilesDropped(box: Box): () => void {
  boxes.add(box);
  return () => {
    boxes.delete(box);
  };
}

const isFiles = (event: DragEvent) => event.dataTransfer?.types.includes("Files") ?? false;

export function installFileDrops() {
  let shown: Box | undefined;
  let timer = 0;
  const show = (box: Box | undefined) => {
    if (box === shown) return;
    shown?.hover(false);
    shown = box;
    shown?.hover(true);
  };
  // Nothing says when a drag leaves the window for good; the events just stop.
  const settle = () => {
    window.clearTimeout(timer);
    timer = window.setTimeout(() => show(undefined), 250);
  };
  // On the window, after every drop target in the page: only what none of them took.
  window.addEventListener("dragover", (event) => {
    if (!isFiles(event) || event.defaultPrevented) return;
    event.preventDefault();
    const box = front();
    if (event.dataTransfer) event.dataTransfer.dropEffect = box ? "copy" : "none";
    show(box);
    settle();
  });
  window.addEventListener("drop", (event) => {
    show(undefined);
    if (!isFiles(event) || event.defaultPrevented) return;
    event.preventDefault();
    const files = Array.from(event.dataTransfer?.files ?? []);
    if (files.length) front()?.drop(files);
  });
}

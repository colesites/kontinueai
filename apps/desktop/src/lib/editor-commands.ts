// Lets the menu bar act on the file being edited: the editor in front offers
// itself here, and menu items run its actions by id.

type Editor = {
  run: (action: string) => boolean;
};

let front: Editor | null = null;

/** The editor in front, until another one takes over or `release` is called. */
export function claimEditor(editor: Editor): () => void {
  front = editor;
  return () => {
    if (front === editor) front = null;
  };
}

export function runEditorAction(action: string): boolean {
  return front?.run(action) ?? false;
}

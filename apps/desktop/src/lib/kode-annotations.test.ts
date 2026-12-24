import { expect, test } from "bun:test";
import {
  addAnnotation,
  annotationPictures,
  annotationTitle,
  formatAnnotations,
  setAnnotationScope,
  takeAnnotations,
} from "./kode-annotations";

test("annotations format for the prompt and clear on take", () => {
  addAnnotation({ kind: "text", source: "File src/app.ts", quote: "const a = 1;\nconst b = 2;", note: "rename these" });
  addAnnotation({
    kind: "element",
    url: "http://localhost:3000/",
    selector: "main > button.cta",
    label: 'button.cta "Sign up"',
    html: '<button class="cta">Sign up</button>',
    note: "make it purple",
  });
  const taken = takeAnnotations();
  expect(taken).toHaveLength(2);
  expect(takeAnnotations()).toHaveLength(0);

  const text = formatAnnotations(taken);
  expect(text).toContain("1. File src/app.ts:\n> const a = 1;\n> const b = 2;\nNote: rename these");
  expect(text).toContain("2. Element on http://localhost:3000/\nSelector: main > button.cta");
  expect(text).toContain("Note: make it purple");
  expect(formatAnnotations([])).toBe("");
  expect(annotationTitle(taken[1])).toBe('button.cta "Sign up"');
});

test("a note stays with the thread it was made in", () => {
  setAnnotationScope("kode:a");
  addAnnotation({ kind: "text", source: "Reply", quote: "x", note: "for a" });
  setAnnotationScope("kode:b");
  expect(takeAnnotations()).toHaveLength(0);
  expect(takeAnnotations("kode:a").map((note) => note.note)).toEqual(["for a"]);
  expect(takeAnnotations("kode:a")).toHaveLength(0);
});

test("a grabbed element brings its looks and its picture", () => {
  setAnnotationScope("kode:c");
  const base = { kind: "element" as const, url: "http://localhost:3000/", selector: "input", label: "input", html: "<input>" };
  addAnnotation({ ...base, note: "", styles: "size: 200x40" });
  addAnnotation({ ...base, note: "Why is this wide?", question: true, picture: "data:image/png;base64,AA==" });
  const taken = takeAnnotations("kode:c");
  const text = formatAnnotations(taken);
  expect(text).toContain("Looks now: size: 200x40");
  expect(text).toContain("Picture: page-note-2.png\nQuestion (answer it, don't change code): Why is this wide?");
  expect(annotationPictures(taken).map((file) => file.filename)).toEqual(["page-note-2.png"]);
});

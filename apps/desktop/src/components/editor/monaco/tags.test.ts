import { expect, test } from "bun:test";
import { closingTagAfter, closingTagName, linkedNames } from "./tags";

const close = (text: string, xml = false) => closingTagAfter(text, text.length, xml);

test("typing > closes the tag it opened", () => {
  expect(close("<div>")).toBe("</div>");
  expect(close('<ul><li class="a">')).toBe("</li>");
  expect(close('<a title="x > y">')).toBe("</a>");
});

test("no closing tag where none belongs", () => {
  expect(close("<br>")).toBeNull();
  expect(close("<img src='a'>")).toBeNull();
  expect(close("<Foo />")).toBeNull();
  expect(close("</div>")).toBeNull();
  expect(close("a -> b >")).toBeNull();
  expect(close("<!-- <div>")).toBeNull();
  // Already closed further on.
  expect(closingTagAfter("<div></div>", 5)).toBeNull();
});

test("closes the inner tag when only the outer one is closed", () => {
  expect(closingTagAfter("<section><div></section>", 14)).toBe("</div>");
});

test("xml keeps case and has no void tags", () => {
  expect(close("<link>", true)).toBe("</link>");
});

test("</ completes the nearest open tag", () => {
  const text = "<main><p>hi</";
  expect(closingTagName(text, text.length)).toBe("p>");
  expect(closingTagName("<br></", 6)).toBeNull();
});

test("both ends of a tag rename together", () => {
  const text = "<div><div>a</div></div>";
  expect(linkedNames(text, 2)?.map((n) => n.start)).toEqual([1, 19]);
  expect(linkedNames(text, 7)?.map((n) => n.start)).toEqual([6, 13]);
  expect(linkedNames(text, 11)).toBeNull();
});

import { expect, test } from "bun:test";
import { linkAt, splitLinks } from "./links";

const urls = (text: string) => splitLinks(text).flatMap((part) => part.url ?? []);

test("finds addresses and leaves the marks around them", () => {
  expect(urls("see https://a.com/b?c=1#d, and (http://x.dev/y).")).toEqual(["https://a.com/b?c=1#d", "http://x.dev/y"]);
  expect(urls("https://en.wikipedia.org/wiki/Rust_(language)")).toEqual(["https://en.wikipedia.org/wiki/Rust_(language)"]);
  expect(urls("www.example.com")).toEqual(["https://www.example.com"]);
  expect(urls("http://localhost:3000/a")).toEqual(["http://localhost:3000/a"]);
  expect(urls("nothing at https:// or a.b here")).toEqual([]);
});

test("keeps every character of the text", () => {
  const text = "a https://b.co/c. d\nwww.e.com!";
  expect(splitLinks(text).map((part) => part.text).join("")).toBe(text);
});

test("knows the address under the caret", () => {
  expect(linkAt("go https://b.co now", 6)).toBe("https://b.co");
  expect(linkAt("go https://b.co now", 1)).toBeNull();
});

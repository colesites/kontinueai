import { expect, test } from "bun:test";
import { isInside, nameOf } from "./paths";

test("names a folder on every system", () => {
  expect(nameOf("/Users/me/app/")).toBe("app");
  expect(nameOf("C:\\Users\\me\\app")).toBe("app");
  expect(nameOf("C:/Users/me/app")).toBe("app");
});

test("tells what is inside a folder, whichever slash was used", () => {
  expect(isInside("/me/app/web", "/me/app")).toBe(true);
  expect(isInside("/me/app", "/me/app/")).toBe(true);
  expect(isInside("/me/app-old", "/me/app")).toBe(false);
  expect(isInside("/me/App", "/me/app")).toBe(false);
  expect(isInside("C:\\Users\\me\\app\\web", "c:/Users/me/app")).toBe(true);
  expect(isInside("C:\\Users\\me\\app-old", "C:/Users/me/app")).toBe(false);
  expect(isInside("/anything", "")).toBe(false);
});

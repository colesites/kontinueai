import { describe, expect, test } from "bun:test";
import { createTranscript, follow, moveCaret, place, type Spot } from "./dictation-text";

const at = (start: number, end = start): Spot => ({ start, end, settled: "" });

describe("live transcript", () => {
  test("a sentence is rewritten as it's heard, then closed", () => {
    const said = createTranscript();
    said.add({ type: "transcript-partial", id: "a", text: "rename the use effect" });
    expect(said.text()).toBe("rename the use effect");
    said.add({ type: "transcript-delta", id: "a", delta: "Rename the useEffect hook." });
    said.add({ type: "transcript-final", id: "a", text: "Rename the useEffect hook." });
    // A late guess doesn't undo the finished sentence.
    said.add({ type: "transcript-partial", id: "a", text: "rename the use" });
    expect(said.settled()).toBe(true);
    said.add({ type: "transcript-partial", id: "b", text: " Then" });
    expect(said.settled()).toBe(false);
    expect(said.text()).toBe("Rename the useEffect hook. Then");
  });

  test("services that only send additions work too", () => {
    const said = createTranscript();
    said.add({ type: "transcript-delta", delta: "Run" });
    said.add({ type: "transcript-delta", delta: " the tests" });
    expect(said.text()).toBe("Run the tests");
    expect(said.add({ type: "finish" })).toBe(false);
  });
});

describe("words in the message", () => {
  test("they go at the caret, with spaces where needed", () => {
    const first = place("Hello world", at(5), "there");
    expect(first.value).toBe("Hello there world");
    expect(first.caret).toBe(11);
    const second = place(first.value, first.spot, "there, my dear");
    expect(second.value).toBe("Hello there, my dear world");
    expect(place("Fixthis", at(3), "now").value).toBe("Fix now this");
    expect(place("", at(0), "Hi").value).toBe("Hi");
  });

  test("editing before the spot moves it along", () => {
    const { value, spot } = place("ab ", at(3), "one two");
    const next = `X${value}`;
    expect(place(next, follow(value, next, spot, "one two"), "one two three").value).toBe("Xab one two three");
  });

  test("a correction is kept and speech goes on after it", () => {
    const { value, spot } = place("", at(0), "open the cider bar");
    const next = "open the sidebar";
    const after = follow(value, next, spot, "open the cider bar");
    expect(place(next, after, "open the cider bar component").value).toBe("open the sidebar component");
  });

  test("typing on from the words doesn't get pushed along", () => {
    const { value, spot } = place("", at(0), "fix the login");
    const next = `${value} page`;
    expect(place(next, follow(value, next, spot, "fix the login"), "fix the login and logout").value).toBe("fix the login page and logout");
  });

  test("settled words re-heard as one word lose nothing", () => {
    const spoken = "rename the use effect";
    const { value, spot } = place("", at(0), spoken);
    const next = `${value},`;
    const after = follow(value, next, spot, spoken);
    expect(place(next, after, "Rename the useEffect hook now").value).toContain("hook now");
    expect(place(next, after, "rename the old use effect hook").value).toBe("rename the use effect, hook");
  });

  test("deleting everything starts clean", () => {
    const { value, spot } = place("", at(0), "one two");
    expect(place("", follow(value, "", spot, "one two"), "one two three").value).toBe("three");
  });

  test("the caret stays with the words unless it was moved away", () => {
    const was = at(4, 9);
    const now = at(4, 14);
    expect(moveCaret(9, was, now, 14)).toBe(14);
    expect(moveCaret(2, was, now, 14)).toBe(2);
    expect(moveCaret(12, was, now, 14)).toBe(17);
  });
});

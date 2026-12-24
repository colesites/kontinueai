import { expect, test } from "bun:test";
import { applyScreens, cleanHtml, type Design, handoffFiles, nextSpot, parseReply, readTokens, type Screen } from "./kode-designs";

const screen = (name: string, extra: Partial<Screen> = {}): Screen => ({ id: name, name, x: 0, y: 0, width: 390, height: 844, html: "<main></main>", ...extra });

test("reads the sentence and the screens", () => {
  const reply = parseReply('Made a sign in screen.\n<screen name="Sign &amp; go" width="390" height="844">\n<style>.page{color:#111}</style><main class="page">Hi</main>\n</screen>');
  expect(reply.text).toBe("Made a sign in screen.");
  expect(reply.drawing).toBeNull();
  expect(reply.screens).toEqual([{ name: "Sign & go", width: 390, height: 844, html: '<style>.page{color:#111}</style><main class="page">Hi</main>' }]);
});

test("a screen still being written shows as it is drawn", () => {
  const reply = parseReply('Working.\n<screen name="Home" width="1440" height="900"><main>Half');
  expect(reply.drawing).toBe("Home");
  expect(reply.screens[0].html).toBe("<main>Half");
  expect(parseReply('Working.\n<screen name="Ho').text).toBe("Working.");
});

test("bad sizes fall back", () => {
  const [drawn] = parseReply('<screen name="A" width="wide" height="-4"><p>a</p></screen>').screens;
  expect([drawn.width, drawn.height]).toEqual([390, 844]);
});

test("scripts and handlers never reach a screen", () => {
  expect(cleanHtml('<div onclick="steal()">a</div><script>bad()</script><a href="javascript:bad()">b</a>')).toBe('<div>a</div><a href="#">b</a>');
  expect(cleanHtml("<p>a</p><script>half")).toBe("<p>a</p>");
});

test("same name replaces, a new name goes beside", () => {
  const before = [screen("Home", { x: 10, y: 20 })];
  const after = applyScreens(before, [
    { name: "home", width: 390, height: 900, html: "<p>new</p>" },
    { name: "Detail", width: 390, height: 844, html: "<p>d</p>" },
  ]);
  expect(after).toHaveLength(2);
  expect(after[0]).toMatchObject({ id: "Home", name: "Home", x: 10, y: 20, height: 900, html: "<p>new</p>" });
  expect(after[1]).toMatchObject({ x: 10 + 390 + 96, y: 20 });
  expect(nextSpot([])).toEqual({ x: 0, y: 0 });
});

test("tokens come from the CSS, most used first", () => {
  const tokens = readTokens([{ html: '<style>.a{color:#111;gap:8px;padding:12px 8px;font-size:14px}.b{background:#111;border-radius:10px;color:#fff}</style><p style="font-size:14px">x</p>' }]);
  expect(tokens.colors).toEqual([["#111", 2], ["#fff", 1]]);
  expect(tokens.sizes).toEqual([["14px", 2]]);
  expect(tokens.spacing[0]).toEqual(["8px", 2]);
  expect(tokens.radii).toEqual([["10px", 1]]);
});

test("the handoff has a spec and one file per screen", () => {
  const design: Design = { id: "d", name: "Checkout flow", projectPath: "/p", createdAt: 0, updatedAt: 0, screens: [screen("Cart"), screen("Cart!")], messages: [{ id: "1", role: "user", text: "A cart", at: 0 }] };
  const { folder, files } = handoffFiles(design);
  expect(folder).toBe(".kode/designs/checkout-flow");
  expect(files.map((file) => file.path)).toEqual([`${folder}/README.md`, `${folder}/cart.html`, `${folder}/cart-2.html`]);
  expect(files[0].content).toContain("- [Cart](./cart.html), 390 by 844");
  expect(files[0].content).toContain("- A cart");
});

import { describe, expect, test } from "bun:test";
import { ownerOf, pluginOwner, readPixels } from "./logos";

const SIDE = 40;
const paint = (color: (x: number, y: number) => number[]) => {
  const data = new Uint8ClampedArray(SIDE * SIDE * 4);
  for (let y = 0; y < SIDE; y++) for (let x = 0; x < SIDE; x++) data.set(color(x, y), (y * SIDE + x) * 4);
  return data;
};
const inside = (x: number, y: number) => x > 9 && x < 30 && y > 9 && y < 30;

describe("whose logo", () => {
  test("comes from where the plugin is published", () => {
    expect(ownerOf("https://github.com/stripe/ai.git#path=providers/claude")).toBe("stripe");
    expect(ownerOf("git@github.com:canva-sdks/skills.git")).toBe("canva-sdks");
    expect(ownerOf("obra/superpowers-marketplace#plugin=superpowers")).toBe("obra");
    for (const none of ["/Users/me/plugins/mine", "~/plugins/mine", "https://gitlab.com/a/b", "", null]) expect(ownerOf(none)).toBeNull();
  });

  test("plugins Anthropic hosts for others show the other maker", () => {
    expect(pluginOwner("linear", "anthropics/claude-plugins-official#path=external_plugins/linear")).toBe("linear");
    expect(pluginOwner("feature-dev", "anthropics/claude-plugins-official")).toBe("anthropics");
    // Someone else's plugin called "github" isn't GitHub's.
    expect(pluginOwner("github", "somebody/tools")).toBe("somebody");
  });
});

describe("looking at a logo", () => {
  test("GitHub's generated pattern isn't a logo", () => {
    expect(readPixels(paint((x, y) => (inside(x, y) ? [120, 180, 90, 255] : [240, 240, 240, 255])), SIDE).generated).toBe(true);
    expect(readPixels(paint((x, y) => (inside(x, y) ? [120, 180, 90, 255] : [255, 255, 255, 255])), SIDE).generated).toBe(false);
    // A colourful picture that happens to sit on the same grey is kept.
    expect(readPixels(paint((x, y) => (inside(x, y) ? [x * 8, y * 6, 90, 255] : [240, 240, 240, 255])), SIDE).generated).toBe(false);
  });

  test("a see-through logo gets a backdrop only where it would vanish", () => {
    const logo = (color: number[]) => readPixels(paint((x, y) => (inside(x, y) ? [...color, 255] : [0, 0, 0, 0])), SIDE).plate;
    expect(logo([10, 10, 20])).toBe("light");
    expect(logo([255, 255, 255])).toBe("dark");
    expect(logo([230, 90, 40])).toBeNull();
    expect(readPixels(paint(() => [0, 0, 0, 255]), SIDE).plate).toBeNull();
  });
});

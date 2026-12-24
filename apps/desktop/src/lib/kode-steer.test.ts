import { expect, test } from "bun:test";
import { addSteering, markHandedOver, steeringSlot, takeHandedOver, takeSteering } from "./kode-steer";

test("messages wait per chat until they're read", () => {
  addSteering("a", { id: "1", text: "one", annotations: [] });
  addSteering("a", { id: "2", text: "two", annotations: [] });
  addSteering("b", { id: "3", text: "three", annotations: [] });
  expect(takeSteering("a", ["2"]).map((m) => m.text)).toEqual(["two"]);
  expect(takeSteering("a").map((m) => m.text)).toEqual(["one"]);
  expect(steeringSlot.get().a).toEqual([]);
  expect(steeringSlot.get().b).toHaveLength(1);
});

test("a hand-over is used once", () => {
  markHandedOver("a");
  expect(takeHandedOver("a")).toBe(true);
  expect(takeHandedOver("a")).toBe(false);
});

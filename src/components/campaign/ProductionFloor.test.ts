import { describe, expect, it } from "vitest";
import { stationState } from "./ProductionFloor";

describe("production floor states come from the stored phase state", () => {
  it("maps every backend state to a visible state", () => {
    expect(stationState("inventory", "running", false)).toBe("working");
    expect(stationState("qa", "running", false)).toBe("reviewing");
    expect(stationState("creative", "review", false)).toBe("waiting");
    expect(stationState("edit", "blocked", true)).toBe("blocked");
    expect(stationState("copy", "failed", false)).toBe("failed");
    expect(stationState("inventory", "approved", false)).toBe("done");
    expect(stationState("publish", "pending", true)).toBe("idle");
  });
  it("never animates a station that has not started", () => {
    expect(stationState("creative", "pending", false)).toBe("idle");
  });
});

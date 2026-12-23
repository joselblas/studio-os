import { describe, expect, it } from "vitest";
import { isLatest, jobState, newest, timeOf, type Exec } from "./studio-context";

const e = (id: string, state: string, plan: Exec["plan"] = {}, error: string | null = null) => ({ id, state, plan, error, steps: [] }) as unknown as Exec;

describe("jobs", () => {
  it("tell a stop from a failure", () => {
    expect(jobState(e("a", "failed", {}, "Stopped by you."))).toBe("stopped");
    expect(jobState(e("a", "failed", {}, "timeout"))).toBe("failed");
    expect(jobState(e("a", "review_requested"))).toBe("review");
  });
  it("follow a piece through its changes and retries", () => {
    const all = [e("v3", "running", { follows: "v2" }), e("v2", "failed", { revises: "v1" }), e("v1", "rejected")];
    expect(newest(all, "v1")?.id).toBe("v3");
    expect(newest(all, "v1", ["v2"])?.id).toBe("v1");
    expect(isLatest(all, all[1])).toBe(false);
    expect(newest(all, "gone")).toBeUndefined();
  });
});

it("reads a time only when the note is a time", () => {
  expect(timeOf("10:00")).toBe("10:00");
  expect(timeOf("bring the contract")).toBe("");
});

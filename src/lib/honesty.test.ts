import { describe, expect, it } from "vitest";
import { costLabel, isDryRun, runModeLabel, tokensLabel, usageTotals, type RunLike } from "./honesty";

const run = (o: Partial<RunLike>): RunLike => ({ mode: "live", status: "done", tokens_in: null, tokens_out: null, cost_estimate: null, cost_measured: false, ...o });

describe("honesty labels", () => {
  it("calls simulated and dry_run runs DRY RUN", () => {
    expect(runModeLabel("simulated")).toBe("DRY RUN");
    expect(runModeLabel("dry_run")).toBe("DRY RUN");
    expect(runModeLabel("live")).toBe("LIVE");
    expect(isDryRun("live")).toBe(false);
  });
  it("shows missing numbers as unavailable, never zero", () => {
    expect(tokensLabel(null)).toBe("unavailable");
    expect(tokensLabel(0)).toBe("0");
    expect(costLabel(null, false)).toBe("unavailable");
  });
  it("marks flat-rate cost as estimated and measured cost as plain", () => {
    expect(costLabel(0.0123, false)).toBe("$0.0123 (estimated)");
    expect(costLabel(0.0123, true)).toBe("$0.0123");
  });
  it("excludes dry runs from totals and keeps unknown as null", () => {
    const t = usageTotals([run({ mode: "simulated", tokens_in: 900, tokens_out: 700, cost_estimate: 0.02 }), run({})]);
    expect(t.realRuns).toBe(1);
    expect(t.dryRuns).toBe(1);
    expect(t.tokens).toBeNull();
    expect(t.cost).toBeNull();
  });
  it("sums only reported tokens of real runs", () => {
    const t = usageTotals([run({ tokens_in: 10, tokens_out: 5 }), run({ tokens_in: 1, tokens_out: null }), run({})]);
    expect(t.tokens).toBe(16);
  });
  it("reports cost as measured only when every cost row is measured", () => {
    expect(usageTotals([run({ cost_estimate: 1, cost_measured: true })]).costMeasured).toBe(true);
    expect(usageTotals([run({ cost_estimate: 1, cost_measured: true }), run({ cost_estimate: 2, cost_measured: false })]).costMeasured).toBe(false);
  });
});

// Pure helpers that turn run facts into the label a person sees.
// Rule: a number is only shown as measured when the provider reported it. Dry runs carry no numbers.

export type RunMode = "live" | "simulated" | "dry_run" | string;

export function isDryRun(mode: RunMode): boolean {
  return mode === "simulated" || mode === "dry_run";
}

export function runModeLabel(mode: RunMode): string {
  return isDryRun(mode) ? "DRY RUN" : "LIVE";
}

export function tokensLabel(n: number | null | undefined): string {
  return n == null ? "unavailable" : n.toLocaleString("en-US");
}

/** Cost is never computed from a flat rate. Old rows that still hold one are shown as estimated. */
export function costLabel(cost: number | null | undefined, measured: boolean): string {
  if (cost == null) return "unavailable";
  return `$${cost.toFixed(4)}${measured ? "" : " (estimated)"}`;
}

export interface RunLike {
  mode: RunMode;
  status: string;
  tokens_in: number | null;
  tokens_out: number | null;
  cost_estimate: number | null;
  cost_measured: boolean;
}

/** Totals over real (non dry-run) runs only. */
export function usageTotals(runs: RunLike[]) {
  const real = runs.filter((r) => !isDryRun(r.mode));
  const withTokens = real.filter((r) => r.tokens_in != null || r.tokens_out != null);
  return {
    realRuns: real.length,
    dryRuns: runs.length - real.length,
    tokens: withTokens.length ? withTokens.reduce((a, r) => a + (r.tokens_in ?? 0) + (r.tokens_out ?? 0), 0) : null,
    cost: real.some((r) => r.cost_estimate != null) ? real.reduce((a, r) => a + (r.cost_estimate ?? 0), 0) : null,
    costMeasured: real.some((r) => r.cost_estimate != null) && real.every((r) => r.cost_estimate == null || r.cost_measured),
  };
}

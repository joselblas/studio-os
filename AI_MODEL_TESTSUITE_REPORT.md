# AI Model TestSuite report (2026-12-18)

## Implemented
- Project "AI Model TestSuite" created in the Studio OS DB (`lab::ensure_project`), persists in SQLite.
- Tables lab_models, lab_runs, lab_reviews; commands lab_overview, lab_discover, lab_check_model, lab_check_rayito, lab_run, lab_cancel, lab_review.
- Ollama discovery on Rayito (version, tags, ps, inference, tool probe), OpenCode model discovery and execution backend.
- Scenarios A, B, C, D with synthetic fixtures and independent verifiers (lab_scenarios.rs).
- Sequential cancellable queue, metrics with source labels, scoring, human review and override, leaderboard that declares no winner on thin evidence.
- UI: "AI Lab" view (LabView.tsx), reachable from the nav and from the Studio 3D view (openLab).
- This session: run history rows are now real buttons (keyboard accessible) and inputs got a :focus-visible outline.

## Automated-tested
- `cd src-tauri && cargo test lab`: 17 passed, 3 ignored (the real-provider ones). Uses mocks; mocks are not provider evidence.
- `npx tsc --noEmit` and `cargo check`: clean.

## Real-provider-tested
- Rayito (http://192.168.1.150:11434): connectivity and inference test passed. Installed models seen: qwen3:8b, qwen2.5-coder:7b.
- Benchmark A and D, 1 rep each, persisted in `~/Library/Application Support/studio-os/studio-os.db`:
  - rayito/qwen2.5-coder:7b: A 20.0, D 20.0
  - opencode/big-pickle: A 99.2, D 99.5
- Run history in the DB: 18 completed runs in 5 batches (batch_id distinct per launch): rayito/qwen2.5-coder:7b 8, opencode/big-pickle 8, rayito/qwen3:8b 2. Each batch is one rep per model and scenario. Scores vary slightly between batches for big-pickle (A 99.2 to 99.6, D 99.5 to 99.7) because efficiency depends on wall time. Local qwen2.5-coder scored 20.0 in every batch.
- The "duplicates" are separate launches, not a history bug. Two of them (21:00 and 21:01) came from this session running the real benchmark twice, because the first run's output was filtered away; that cost one extra free big-pickle call per scenario.
- Rayito caveat: Ollama allocated a 4096-token context although 32768 was declared, so the local comparison is not context-matched (recorded in the run metrics).

## Visually verified
- Nothing. The UI was not opened in this session.

## Pending
- Tests B and C on real providers, repeated runs, the other eight remote models, repeats of qwen3:8b on Rayito (one batch exists: A 40.0, D 37.0).
- Remaining hook warnings: tiny text (<12px) in styles.css and a purple/blue gradient at styles.css:120. Not touched.
- Work is not committed.

## Blocked
- Nothing blocked.

## Commands
- Run the app: `cd /Users/joseblas/studio-os && npm run tauri dev`
- Repeat the benchmark: `cd src-tauri && LAB_MODELS=rayito/qwen2.5-coder:7b,opencode/big-pickle LAB_SCENARIOS=A,D LAB_REPS=1 cargo test real_benchmark_run -- --ignored --nocapture`
- Real connectivity: `cargo test real_rayito -- --ignored --nocapture` and `cargo test real_remote_inference_via_opencode -- --ignored --nocapture`

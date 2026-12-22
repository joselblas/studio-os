# Video campaigns

A campaign groups ordinary executions into six phases with human gates. Tables: `campaigns`, `campaign_phases`, `campaign_pieces` (migration 0008). Code: `campaign.rs` (state, facts, publications), `video_tools.rs` (ffprobe, ffmpeg), the playbooks `video.creative_plan` and `video.copy` in `exec.rs`.

| Phase | Gate | How it runs |
|---|---|---|
| 1 Inventory | none | Deterministic ffprobe, read-only, incremental cache by path, size and mtime, thumbnails, probable duplicates |
| 2 Creative | approve the plan | Executor you allowed, from brief, technical inventory summary, approved knowledge and shared memory |
| 3 Editing | none | Productora (contract in `2026-12-22-productora-video-contract.md`). Blocked until it defines the job types. Exports can be attached instead |
| 4 QA | review the videos | Deterministic ffmpeg checks plus frame sheets. Text, framing and sync are marked "needs a person" |
| 5 Copy | approve each caption | Executor, then the fact registry (below) |
| 6 Publication | approve each publication | Guided Meta checklist. No publish-now action exists |

## Rules in code

- Pause, resume, retry: a retry bumps `attempt` and moves the earlier execution and outcome into `history`. Artifacts of earlier attempts and other phases' approvals are kept.
- Fact registry per piece: amounts, years, percentages, quantities and risky commercial phrases are extracted from captions, on-screen text, transcript and concept and start as pending. Two different years in one piece add a conflict item. Fixed checks: people, ownership, commercial data, ear transcription, music licence. Labels: Confirmed, Pending confirmation, Not verified, Not applicable. A piece cannot be approved while anything is not Confirmed or Not applicable.
- Publication approval is per piece and platform and bound to the caption and file it was given for; changing either makes it "approval outdated". Uploading, scheduling and verifying are confirmed by you; the time zone is never assumed; verification needs six checks.
- A revision request names a piece ("el segundo vídeo", "reel 4") and creates a new spec version for that piece only.
- Reception: "prepara ... reels / resumen audiovisual" in a client project creates a campaign and starts the inventory when a media folder is known.

## Capability matrix

| Capability | State |
|---|---|
| Technical inventory, thumbnails, duplicates | implemented, tested with synthetic videos |
| Technical QA of exports | implemented, tested with synthetic videos |
| Fact registry, publication rules, revisions | implemented, tested with synthetic cases |
| Creative plan and copy through executors | implemented; needs a real run to judge quality |
| Editing and motion design | pending: Productora has no `video.montaje` |
| Transcription, semantic analysis, contact sheets | pending |
| Meta Business Suite | guided checklist only |

Synthetic fixtures prove the components. They do not prove that a good video can be produced.

# Productora video contract (proposal)

Status: proposed by Studio OS, not implemented in Productora. Studio OS does not modify the Productora repository and does not contain a second editing engine. Until these job types exist, the Editing phase of a campaign is shown as blocked and the user can attach exports made elsewhere.

Studio OS detects support by reading the file names in `~/Estudio/productora/trabajos/` (no token, no network). It expects three job types:

| Job type | Purpose | Heavy |
|---|---|---|
| `video.inventario` | Transcription and semantic analysis of a media library, with the same incremental cache idea as the technical inventory | yes |
| `video.montaje` | Render one piece from a spec (the approach of `make916.py`: ffmpeg, Pillow, numpy) | yes |
| `video.control` | Deeper QA than Studio OS runs locally (for example subtitle fit), optional | no |

Studio OS already does the technical inventory (ffprobe) and the technical QA (dimensions, codec, fps, integrity, black frames, loudness, peaks, frame sheet) by itself. It does not transcribe or describe clips.

## video.inventario

Input `params`: `{ "media_root": str, "cache_dir": str, "transcribe": bool, "language": "es", "only_new": true }`.
Output `result.json`: `{ "clips": [{ "path", "duration", "transcript": {"text", "segments":[{"a","b","text"}], "engine", "language", "by_ear": bool}, "scenes": [{"a","b","note"}] }], "skipped_cached": int }`.
Rules: never write inside `media_root`; transcripts carry `engine` so the fact registry can label them as machine transcription; GPS and location tags are never copied.

## video.montaje

Input `params`: `{ "spec": <piece spec>, "brand": <brand.json content>, "format": "4x5"|"9x16", "out": str }`.
Piece spec (the shape of the existing `v1.json`): `{ "name", "mode", "segs": [{"clip","start","end"}], "titles": [{"a","b","text","size"}], "labels": [{"a","b","tag","text","y"}], "caps": [{"clip","a","b","text"}], "endcard": {"big","lines":[...]}, "music": {...}, "transcript": str }`.
Output: the mp4 (H.264, AAC, 24 fps, 1080x1350 or 1080x1920, about -14 LUFS) and `result.json` `{ "out", "spec_version", "duration", "log" }`.
Rules: GPS is removed on export; brand values (fonts, colours, end card) come from `brand` and never from global styles; the same spec and the same sources give the same video.

## video.control

Input `params`: `{ "video": str, "spec": {...} }`. Output: `{ "checks": [{"name","ok":true|false|null,"detail"}], "frames": [paths] }`. `ok: null` means a person must look.

## Versions and revisions

Studio OS keeps `spec_version` and the previous specs per piece. A revision such as "the second video starts too slowly" changes only that piece's spec (a new version) and asks for one new render of that piece. Other pieces and earlier approvals are untouched.

## What stays in Studio OS

Approvals, the fact registry, per-publication approval and the guided Meta checklist. Nothing here publishes or schedules anything.

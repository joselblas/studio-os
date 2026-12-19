# Changelog

## 0.2.1

- Fixed: the sidebar footer showed a hardcoded v0.1.0. It now shows the real app version, the same one as Settings > About.

## 0.2.0

- Settings rebuilt as six tabs: General, AI Providers & Models, Agents & Automation, Usage & Consumption, Workspace & Data, About. Every control is wired to the backend and persisted.
- In-app updates: check, download with progress, signature-verified install and restart, from GitHub Releases (Tauri updater).
- AI Lab: Model Intelligence computed from stored benchmark runs (per-task recommendation, completion rate, tool reliability, evidence quality, cost provenance) and Round 1 vs Round 2 comparison.
- Demo content removed from the normal experience. A fresh install starts empty; rows from earlier versions are hidden, not deleted.
- Fixed: "Clear samples" deleted every agent run, and "Reset to samples" wiped all data. The reset is gone and clearing only removes rows flagged as demo content.

## 0.1.0

- First working desktop app: 3D studio, agents, projects, tasks, SQLite persistence.

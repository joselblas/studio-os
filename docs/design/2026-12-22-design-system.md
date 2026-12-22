# Studio OS design system v1: Paper & Ink

Source of truth: `src/styles.css` (tokens at the top). Live specimen: `docs/design/specimen.html` (open via `npm run dev`, then `/docs/design/specimen.html`).

## 1. Direction

Studio OS is the studio's working surface, so it looks like paper, ink and a proof mark, not a dashboard.

- Paper: warm off-white surfaces in four steps. Content sits on the canvas, navigation is recessed, objects are raised.
- Ink: near-black warm text and heavy rules. A 2px ink rule under every view title is the masthead; it is the product's main recurring detail.
- Serif for titles and figures (system `ui-serif`, New York on macOS), sans for UI, mono for data. Editorial structure comes from type and rules, not boxes.
- One expressive colour, signal vermilion, and it means one thing: this needs the director (approvals, selection marker, focus). Everything else that is coloured is status or department, and both carry a word or a dot beside them.
- The 3D studio stays dark, as a lightbox set into the paper shell, retinted to warm ink so it belongs.

Family fit: Hireframe and Criterio Studio can share the type roles, the rule system, the 4px radius and the contrast rules; Studio OS owns the paper/ink palette, serif display and vermilion.

## 2. Foundations

Colour tokens (hex in `styles.css`):

| Role | Token |
|---|---|
| Surfaces | paper-0 raised, paper-1 canvas, paper-2 recessed, paper-3 pressed |
| Text | ink-1 primary, ink-2 secondary, ink-3 labels (lowest allowed for text), ink-4 disabled only |
| Lines | rule (hairline), rule-strong (control borders) |
| Attention | signal, signal-strong, signal-wash |
| Status | st-plan (planning, simulated), st-ok (active, live), st-warn (review, estimated), st-bad (failed, destructive), st-idle (done, parked) |
| Departments | dept-game, video, app, design, clients, media, ai |

Contrast: ink-1 16:1, ink-2 8:1, ink-3 5:1 and signal 4.9:1 on paper-1. All text tokens meet WCAG AA. Never convey state by colour alone: status is always dot plus word.

Type scale (px): micro 10.5 (uppercase eyebrow, +0.09em), small 12, body 13, lead 14, h3 16, h2 20, h1 28, figures 26. Tabular numerals everywhere.

Space: 4px base (4, 8, 12, 16, 24, 32). View padding 28/32. Row padding 10/12.

Shape: radius 2 (badges), 4 (controls, cards), 6 (modals). Borders do the work; shadow only on things that float (modal, toast).

Motion: 90ms hover/press, 160ms enter. Reduced-motion is respected globally.

Icons: 24px grid, 1.5 stroke, outline only, `currentColor`. No emoji anywhere in UI.

Focus: 2px signal ring offset by 2px of canvas, on every control (`:focus-visible`).

## 3. Components

- Shell: 216px recessed sidebar (collapses to icons below 1000px wide), main canvas, serif view header with ink rule.
- Navigation item: default ink-2; hover paper-3; active raised paper with ink text and a 2px signal bar on the leading edge.
- Buttons: default (paper, rule border), primary (ink, one per view), signal (decisions: approve), danger, ghost, small. States: hover, pressed, focus, disabled, loading (`.loading`).
- Inputs: paper-0, rule-strong border; hover darkens border, focus shows signal ring, disabled recessed.
- Lists and rows: hairline separated, no boxes. Selected row: raised with signal edge.
- Cards: only for discrete objects (project, agent, idea, client detail). Department colour as a 3px top edge.
- Status mark (`.badge`): 2px-radius outlined tag, dot plus word, colour from the status token. Sample data is dashed.
- Stats row: one ruled strip, figures in serif.
- Tabs and segmented control: underline with signal for tabs; recessed track with raised thumb for segmented.
- Tables: recessed header with uppercase eyebrow, hairline rows, mono figures.
- Modal: raised paper, 1px ink border, serif title, ruled footer. Toast: ink slip with a status edge.
- Empty state: dashed frame, outline icon, one line, one action.
- Contextual panel (Studio): full-height paper panel docked to the right edge of the stage, ruled with ink.
- Calendar: ruled grid; today is signal wash with a top bar; event kinds map to status colours.
- Charts and bars: 3 to 4px flat bars in status colours or department colour; no gradients.

## 4. Screens

All eleven views use the same shell, header, rows, cards, badges and tokens: Studio, Projects, Tasks (kanban), Agents, Control Room, Workspace, AI Lab, Clients, Calendar, Ideas, Settings. No view has its own visual language; per-view differences are layout only.

## 5. Implementation notes

- Legacy variable names (`--panel`, `--text-dim`, `--accent`...) are aliases to the new tokens so older views render correctly. Migrate to the semantic names as views are touched, then drop the alias block.
- `WorkspaceView` previously referenced undefined variables (`--bg-hover`, `--bg-code`, `--font-body`, `--error`); they are now defined as aliases. It still uses heavy inline styles and is the best candidate for a follow-up cleanup.
- Agent avatar colours come from seeded database data (`db.rs`) and are still the old saturated hues. Retuning them means changing seed data and existing databases, so it was left alone.
- No new dependencies. Fonts are system stacks.

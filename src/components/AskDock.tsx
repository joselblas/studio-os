import { useEffect, useState } from "react";
import { Character } from "../vendor/ai-core-ui";
import { ASK_EVENT, DOCK_EVENT, useStudio } from "../studio-context";
import { RoomChat } from "./RoomChat";

/** Nora on every other screen: closed she is a button, open she is the same conversation as home. */
export function AskDock({ hidden }: { hidden: boolean }) {
  const { data } = useStudio();
  const [open, setOpen] = useState(false);
  const nora = data.agents.find((a) => a.lead_of === "studio");
  useEffect(() => {
    // Words sent from a page that has no ask bar open: open it, then hand them over.
    const f = (e: Event) => {
      const detail = (e as CustomEvent<string>).detail;
      setOpen(true);
      window.setTimeout(() => window.dispatchEvent(new CustomEvent(ASK_EVENT, { detail, cancelable: true })), 60);
    };
    window.addEventListener(DOCK_EVENT, f);
    return () => window.removeEventListener(DOCK_EVENT, f);
  }, []);
  if (!open && hidden) return null; // home has the bar itself; the full floor can still open the dock
  if (!open)
    return (
      <button className="dock-pill" onClick={() => setOpen(true)}>
        <Character id={nora?.id ?? "agent-nora"} color={nora?.color ?? "#2350e8"} size={2} bubble={false} />
        Ask {nora?.name ?? "Nora"} <kbd>⌘K</kbd>
      </button>
    );
  return (
    <section className="dock" aria-label="Ask the studio" onKeyDown={(e) => e.key === "Escape" && setOpen(false)}>
      <button className="btn ghost small dock-close" onClick={() => setOpen(false)}>Close</button>
      <RoomChat department="studio" projectId={null} placeholder="Ask for anything…" suggestions={[]} autoFocus welcome={<p>Tell me what you need.</p>} />
    </section>
  );
}

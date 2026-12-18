import { useMemo, useState } from "react";
import { api } from "../api";
import type { Bootstrap } from "../types";

interface Props {
  data: Bootstrap;
  onReload: () => Promise<void>;
  showToast: (msg: string, error?: boolean) => void;
}

const KINDS = ["deadline", "call", "publish", "milestone"] as const;

export function CalendarView({ data, onReload, showToast }: Props) {
  const [monthOffset, setMonthOffset] = useState(0);
  const [adding, setAdding] = useState<string | null>(null); // date string when adding

  const { days, monthLabel } = useMemo(() => {
    const now = new Date();
    const base = new Date(now.getFullYear(), now.getMonth() + monthOffset, 1);
    const year = base.getFullYear();
    const month = base.getMonth();
    const firstWeekday = (base.getDay() + 6) % 7; // Monday-first
    const daysInMonth = new Date(year, month + 1, 0).getDate();
    const cells: (string | null)[] = [];
    for (let i = 0; i < firstWeekday; i++) cells.push(null);
    for (let d = 1; d <= daysInMonth; d++) {
      cells.push(`${year}-${String(month + 1).padStart(2, "0")}-${String(d).padStart(2, "0")}`);
    }
    while (cells.length % 7 !== 0) cells.push(null);
    return {
      days: cells,
      monthLabel: base.toLocaleDateString("en-GB", { month: "long", year: "numeric" }),
    };
  }, [monthOffset]);

  const todayStr = new Date().toISOString().slice(0, 10);

  const eventsByDate = useMemo(() => {
    const map: Record<string, typeof data.calendar> = {};
    for (const ev of data.calendar) {
      (map[ev.date] ??= []).push(ev);
    }
    return map;
  }, [data.calendar]);

  return (
    <div className="view">
      <div className="view-header">
        <div>
          <div className="view-title">Calendar</div>
          <div className="view-subtitle">{monthLabel}</div>
        </div>
        <div style={{ display: "flex", gap: 8 }}>
          <button className="btn small" onClick={() => setMonthOffset(monthOffset - 1)}>← Prev</button>
          <button className="btn small" onClick={() => setMonthOffset(0)}>Today</button>
          <button className="btn small" onClick={() => setMonthOffset(monthOffset + 1)}>Next →</button>
        </div>
      </div>

      <div className="calendar-grid">
        {["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"].map((d) => (
          <div key={d} style={{ fontSize: 11, fontWeight: 700, color: "var(--text-faint)", textTransform: "uppercase", letterSpacing: "0.8px", padding: "0 0 6px 4px" }}>
            {d}
          </div>
        ))}
        {days.map((date, i) =>
          date === null ? (
            <div key={`empty-${i}`} />
          ) : (
            <div className={`cal-day ${date === todayStr ? "today" : ""}`} key={date}>
              <div className="num">{Number(date.slice(8, 10))}</div>
              {(eventsByDate[date] ?? []).map((ev) => (
                <div
                  className={`cal-event ${ev.kind}`}
                  key={ev.id}
                  title={`${ev.title}${ev.notes ? " — " + ev.notes : ""}`}
                  onClick={() => {
                    if (confirm(`Delete "${ev.title}"?`)) {
                      api.deleteCalendarEvent(ev.id).then(onReload);
                    }
                  }}
                >
                  {ev.title}
                </div>
              ))}
              <button
                className="btn ghost small"
                style={{ padding: "2px 6px", marginTop: 2, opacity: 0.55 }}
                onClick={() => setAdding(date)}
                title="Add event"
              >
                +
              </button>
            </div>
          )
        )}
      </div>

      {adding && (
        <AddEventModal
          date={adding}
          onClose={() => setAdding(null)}
          onSaved={async () => {
            setAdding(null);
            await onReload();
            showToast("Event added");
          }}
        />
      )}
    </div>
  );
}

function AddEventModal({ date, onClose, onSaved }: { date: string; onClose: () => void; onSaved: () => void }) {
  const [title, setTitle] = useState("");
  const [kind, setKind] = useState<string>("milestone");
  const [notes, setNotes] = useState("");

  const save = async () => {
    if (!title.trim()) return;
    await api.createCalendarEvent({ title: title.trim(), date, kind, notes });
    onSaved();
  };

  return (
    <div className="modal-overlay" onClick={onClose}>
      <div className="modal" onClick={(e) => e.stopPropagation()}>
        <h2>Add event · {date}</h2>
        <div className="field">
          <label>Title</label>
          <input value={title} onChange={(e) => setTitle(e.target.value)} autoFocus placeholder="e.g. Client review call" />
        </div>
        <div className="field">
          <label>Type</label>
          <select value={kind} onChange={(e) => setKind(e.target.value)}>
            {KINDS.map((k) => (
              <option key={k} value={k}>{k}</option>
            ))}
          </select>
        </div>
        <div className="field">
          <label>Notes</label>
          <textarea value={notes} onChange={(e) => setNotes(e.target.value)} />
        </div>
        <div className="modal-actions">
          <button className="btn" onClick={onClose}>Cancel</button>
          <button className="btn primary" onClick={save} disabled={!title.trim()}>Add</button>
        </div>
      </div>
    </div>
  );
}
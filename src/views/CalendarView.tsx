import { useMemo, useState } from "react";
import { api } from "../api";
import type { Bootstrap } from "../types";
import { localDate, timeOf, useStudio } from "../studio-context";

interface Props {
  data: Bootstrap;
  onReload: () => Promise<void>;
  showToast: (msg: string, error?: boolean) => void;
}

export function CalendarView({ data, onReload, showToast }: Props) {
  const [monthOffset, setMonthOffset] = useState(0);
  const { ask } = useStudio();
  const [removing, setRemoving] = useState<string | null>(null);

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

  const todayStr = localDate();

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
          <div className="view-title">Agenda</div>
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
                  title={`${timeOf(ev.notes)} ${ev.title}. Click to remove.`}
                  onClick={() => {
                    if (removing !== ev.id) return setRemoving(ev.id);
                    api.deleteCalendarEvent(ev.id).then(onReload).then(() => showToast("Removed from the agenda"), (e) => showToast(String(e), true));
                  }}
                  onMouseLeave={() => setRemoving(null)}
                >
                  {removing === ev.id ? "Remove it?" : `${timeOf(ev.notes)} ${ev.title}`.trim()}
                </div>
              ))}
              <button
                className="btn ghost small"
                style={{ padding: "2px 6px", marginTop: 2, opacity: 0.55 }}
                onClick={() => ask(`Put in the agenda on ${date}: `)}
                title="Add event"
              >
                +
              </button>
            </div>
          )
        )}
      </div>
    </div>
  );
}

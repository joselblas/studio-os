import type { ReactNode } from "react";

export interface NavItem {
  id: string;
  label: string;
  icon: ReactNode;
  /** The colour of its tile. Each section keeps its own, in every theme. */
  tone: string;
  badge?: number;
  badgeLabel?: string;
  /** Someone is really working there now. */
  live?: boolean;
  children?: Omit<NavItem, "children">[];
}

export interface SideNavProps {
  mark: ReactNode;
  name: ReactNode;
  items: NavItem[];
  active: string;
  onSelect: (id: string) => void;
  /** The next thing in the agenda: a calendar leaf at the bottom. */
  next?: { month: string; day: string; title: string; when: string; onOpen: () => void } | null;
  settings: { id: string; label: string; icon: ReactNode };
  theme: { dark: boolean; onToggle: () => void; label: string };
  update?: { label: string; onOpen: () => void } | null;
  footer?: ReactNode;
}

function Item({ item, active, sub, onSelect }: { item: Omit<NavItem, "children">; active: boolean; sub?: boolean; onSelect: (id: string) => void }) {
  return (
    <button className="aic-nav-item" data-sub={sub ? "" : undefined} data-active={active ? "" : undefined} style={{ ["--tone" as string]: item.tone }} aria-current={active ? "page" : undefined} title={item.label} onClick={() => onSelect(item.id)}>
      <span className="aic-tile">{item.icon}</span>
      <span className="aic-nav-label">{item.label}</span>
      {item.live && <span className="aic-live" role="img" aria-label="working" />}
      {!!item.badge && <span className="aic-badge" aria-label={item.badgeLabel}>{item.badge}</span>}
    </button>
  );
}

/** Few sections, big targets; what needs you and what comes next live at the bottom. */
export function SideNav(p: SideNavProps) {
  return (
    <nav className="aic-nav" aria-label="Main">
      <div className="aic-brand">{p.mark}<span className="aic-brand-name">{p.name}</span></div>
      <div className="aic-nav-list">
        {p.items.map((it) => {
          const inside = it.children?.some((c) => c.id === p.active);
          const open = p.active === it.id || inside;
          return (
            <div key={it.id}>
              <Item item={it} active={p.active === it.id} onSelect={p.onSelect} />
              {open && it.children && <div className="aic-nav-sub">{it.children.map((c) => <Item key={c.id} item={c} sub active={p.active === c.id} onSelect={p.onSelect} />)}</div>}
            </div>
          );
        })}
      </div>
      <div className="aic-nav-foot">
        {p.next && (
          <button className="aic-next" onClick={p.next.onOpen}>
            <span className="aic-leaf"><i>{p.next.month}</i><b>{p.next.day}</b></span>
            <span className="aic-next-text"><span>{p.next.title}</span><small>{p.next.when}</small></span>
          </button>
        )}
        <div className="aic-nav-row">
          <Item item={{ ...p.settings, tone: "var(--aic-ink)" }} active={p.active === p.settings.id} onSelect={p.onSelect} />
          <button className="aic-theme" onClick={p.theme.onToggle} aria-label={p.theme.label} title={p.theme.label}>
            <svg width="18" height="18" viewBox="0 0 12 12" shapeRendering="crispEdges" aria-hidden="true">
              {p.theme.dark
                ? <path fill="currentColor" d="M5 0h2v2H5zM5 10h2v2H5zM0 5h2v2H0zM10 5h2v2h-2zM4 3h4v1h1v4H8v1H4V8H3V4h1zM2 2h1v1H2zM9 2h1v1H9zM2 9h1v1H2zM9 9h1v1H9z" />
                : <path fill="currentColor" d="M4 1h3v1H6v1H5v4h1v1h1v1h3V8h1v2h-1v1H9v1H4v-1H3v-1H2V9H1V4h1V3h1V2h1z" />}
            </svg>
          </button>
        </div>
        {p.update && <button className="aic-update" onClick={p.update.onOpen}><span aria-hidden="true" />{p.update.label}</button>}
        {p.footer && <div className="aic-foot-note">{p.footer}</div>}
      </div>
    </nav>
  );
}

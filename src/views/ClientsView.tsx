import { useState } from "react";
import { ClientDetail } from "../components/Peek";
import { useStudio } from "../studio-context";
import { Icon } from "../components/Icon";

export function ClientsView() {
  const { data, ask } = useStudio();
  const [selected, setSelected] = useState<string | null>(null);
  const client = data.clients.find((c) => c.id === selected) ?? data.clients[0] ?? null;
  return (
    <div className="view">
      <div className="view-header">
        <div>
          <div className="view-title">Clients</div>
          <div className="view-subtitle">{data.clients.length === 1 ? "1 client" : `${data.clients.length} clients`}. Click any text to change it.</div>
        </div>
        <button className="btn primary" onClick={() => ask("Add a client: ")}><Icon name="plus" size={14} /> New client</button>
      </div>
      {client ? (
        <div className="split">
          <div className="split-list">
            {data.clients.map((c) => (
              <button key={c.id} className="pick-row" aria-current={client.id === c.id ? "true" : undefined} onClick={() => setSelected(c.id)}>
                <strong>{c.name}</strong><small>{c.company || c.email || c.status}</small>
              </button>
            ))}
          </div>
          <ClientDetail key={client.id} id={client.id} />
        </div>
      ) : (
        <div className="empty-state">
          <div className="big"><Icon name="clients" size={28} /></div>
          <div>No clients yet. Say who they are in one line: name, company, email.</div>
        </div>
      )}
    </div>
  );
}

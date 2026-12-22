import { useState } from "react";
import { api } from "../api";
import type { Bootstrap, Client } from "../types";
import { Icon } from "../components/Icon";

interface Props {
  data: Bootstrap;
  onReload: () => Promise<void>;
  showToast: (msg: string, error?: boolean) => void;
}

export function ClientsView({ data, onReload, showToast }: Props) {
  const [selected, setSelected] = useState<string | null>(data.clients[0]?.id ?? null);
  const [creating, setCreating] = useState(false);
  const [editing, setEditing] = useState<Client | null>(null);

  const client = data.clients.find((c) => c.id === selected) ?? data.clients[0] ?? null;
  const clientProjects = client ? data.projects.filter((p) => p.client_id === client.id) : [];

  return (
    <div className="view">
      <div className="view-header">
        <div>
          <div className="view-title">Clients</div>
          <div className="view-subtitle">{data.clients.length} clients</div>
        </div>
        <button className="btn primary" onClick={() => setCreating(true)}>
          <Icon name="plus" size={14} /> New client
        </button>
      </div>

      <div style={{ display: "grid", gridTemplateColumns: "300px 1fr", gap: 18, alignItems: "start" }}>
        <div>
          {data.clients.length === 0 && (
            <div className="empty-state">
              <div className="big"><Icon name="clients" size={28} /></div>
              <div>No clients yet.</div>
            </div>
          )}
          {data.clients.map((c) => (
            <div
              className="list-row"
              key={c.id}
              style={client?.id === c.id ? { borderColor: "var(--accent)" } : undefined}
              onClick={() => setSelected(c.id)}
            >
              <span className="agent-avatar" style={{ background: "var(--paper-3)", color: "var(--ink-1)" }}>
                {c.name.slice(0, 1)}
              </span>
              <div className="grow">
                <div className="name">{c.name}</div>
                <div className="sub">{c.company || "—"}</div>
              </div>
              {c.is_sample && <span className="badge sample">sample</span>}
            </div>
          ))}
        </div>

        {client ? (
          <div className="card" style={{ padding: 22 }}>
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "flex-start" }}>
              <div>
                <h2 style={{ fontSize: 19, letterSpacing: "-0.3px" }}>{client.name}</h2>
                <div style={{ color: "var(--text-dim)", fontSize: 13, marginTop: 3 }}>
                  {client.company} {client.email && <>· {client.email}</>}
                </div>
              </div>
              <div style={{ display: "flex", gap: 8 }}>
                <span className="badge">{client.status}</span>
                <button className="btn small" onClick={() => setEditing(client)}>
                  <Icon name="edit" size={13} /> Edit
                </button>
              </div>
            </div>

            {client.notes && (
              <p style={{ marginTop: 14, color: "var(--text-dim)", fontSize: 13.5, lineHeight: 1.55 }}>
                {client.notes}
              </p>
            )}

            <h3 style={{ fontSize: 12, textTransform: "uppercase", letterSpacing: "0.8px", color: "var(--text-faint)", margin: "20px 0 10px" }}>
              Projects ({clientProjects.length})
            </h3>
            {clientProjects.length === 0 && (
              <div style={{ color: "var(--text-faint)", fontSize: 13 }}>No projects linked to this client.</div>
            )}
            {clientProjects.map((p) => (
              <div className="mini-row" key={p.id}>
                <span style={{ fontWeight: 600 }}>{p.name}</span>
                <span className="meta">{p.status}</span>
              </div>
            ))}
          </div>
        ) : (
          <div className="empty-state">
            <div className="big"><Icon name="user" size={28} /></div>
            <div>Select a client to see details.</div>
          </div>
        )}
      </div>

      {(creating || editing) && (
        <ClientModal
          client={editing}
          onClose={() => { setCreating(false); setEditing(null); }}
          onSaved={async () => {
            setCreating(false);
            setEditing(null);
            await onReload();
            showToast(editing ? "Client updated" : "Client created");
          }}
        />
      )}
    </div>
  );
}

function ClientModal({
  client,
  onClose,
  onSaved,
}: {
  client: Client | null;
  onClose: () => void;
  onSaved: () => void;
}) {
  const [name, setName] = useState(client?.name ?? "");
  const [company, setCompany] = useState(client?.company ?? "");
  const [email, setEmail] = useState(client?.email ?? "");
  const [status, setStatus] = useState(client?.status ?? "active");
  const [notes, setNotes] = useState(client?.notes ?? "");

  const save = async () => {
    if (!name.trim()) return;
    if (client) {
      await api.updateClient({ id: client.id, name: name.trim(), company, email, status, notes });
    } else {
      await api.createClient({ name: name.trim(), company, email, notes });
    }
    onSaved();
  };

  const remove = async () => {
    if (!client) return;
    if (!confirm(`Delete client "${client.name}"?`)) return;
    await api.deleteClient(client.id);
    onSaved();
  };

  return (
    <div className="modal-overlay" onClick={onClose}>
      <div className="modal" onClick={(e) => e.stopPropagation()}>
        <h2>{client ? "Edit client" : "New client"}</h2>
        <div className="field">
          <label>Name</label>
          <input value={name} onChange={(e) => setName(e.target.value)} autoFocus />
        </div>
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 12 }}>
          <div className="field">
            <label>Company</label>
            <input value={company} onChange={(e) => setCompany(e.target.value)} />
          </div>
          <div className="field">
            <label>Email</label>
            <input value={email} onChange={(e) => setEmail(e.target.value)} />
          </div>
        </div>
        <div className="field">
          <label>Status</label>
          <select value={status} onChange={(e) => setStatus(e.target.value)}>
            <option value="active">Active</option>
            <option value="prospect">Prospect</option>
            <option value="archived">Archived</option>
          </select>
        </div>
        <div className="field">
          <label>Notes</label>
          <textarea value={notes} onChange={(e) => setNotes(e.target.value)} />
        </div>
        <div className="modal-actions">
          {client && (
            <button className="btn danger" onClick={remove} style={{ marginRight: "auto" }}>
              <Icon name="trash" size={13} /> Delete
            </button>
          )}
          <button className="btn" onClick={onClose}>Cancel</button>
          <button className="btn primary" onClick={save} disabled={!name.trim()}>
            {client ? "Save" : "Create"}
          </button>
        </div>
      </div>
    </div>
  );
}
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api } from "../api";
import { DEPT_MAP } from "../studio/departments";
import type { ChatMessage, ChatModels, ChatRoute } from "../types";
import { Icon } from "./Icon";
import { Markdown } from "./Markdown";

interface Props {
  department: string;
  projectId: string | null;
  projectName: string | null;
  suggestions: string[];
  showToast: (msg: string, error?: boolean) => void;
  onReload: () => Promise<void>;
  greeting?: string;
  /** Reception hands a conversation to a room (and project). */
  onOpenRoom?: (room: string, projectId: string | null) => void;
}

const INTENT_LABEL: Record<string, string> = { question: "Question", proposal: "Proposal", task: "Task request" };

export function RoomChat({ department, projectId, projectName, suggestions, showToast, onReload, greeting, onOpenRoom }: Props) {
  const [threadId, setThreadId] = useState<string | null>(null);
  const [messages, setMessages] = useState<ChatMessage[]>([]);
  const [progress, setProgress] = useState<Record<string, string>>({});
  const [text, setText] = useState("");
  const [model, setModel] = useState<string>("");
  const [models, setModels] = useState<ChatModels | null>(null);
  const [preview, setPreview] = useState<ChatRoute | null>(null);
  const [sending, setSending] = useState(false);
  const endRef = useRef<HTMLDivElement>(null);

  const load = useCallback(async () => {
    const t = await api.chatThread(department, projectId);
    setThreadId(t.thread_id);
    setMessages(t.messages);
  }, [department, projectId]);

  useEffect(() => {
    setMessages([]);
    setPreview(null);
    load().catch((e) => showToast(String(e), true));
  }, [load, showToast]);

  useEffect(() => {
    api.chatModels().then(setModels).catch(() => {});
  }, []);

  useEffect(() => {
    const un = listen<{ thread_id: string; message_id: string; status: string; progress: string }>("chat://update", (ev) => {
      const u = ev.payload;
      if (u.thread_id !== threadId) return;
      if (u.status === "pending") {
        setProgress((p) => ({ ...p, [u.message_id]: u.progress }));
      } else {
        load();
      }
    });
    return () => {
      un.then((f) => f());
    };
  }, [threadId, load]);

  useEffect(() => {
    endRef.current?.scrollIntoView({ block: "end" });
  }, [messages.length, progress]);

  // Debounced routing preview: shows who will answer and with what before sending.
  useEffect(() => {
    if (text.trim().length < 6) {
      setPreview(null);
      return;
    }
    const h = window.setTimeout(() => {
      api.chatRoutePreview(department, projectId, text, model || null).then(setPreview).catch(() => setPreview(null));
    }, 350);
    return () => window.clearTimeout(h);
  }, [text, department, projectId, model]);

  const pending = messages.some((m) => m.status === "pending");

  const send = async (t: string) => {
    const body = t.trim();
    if (!body || sending || pending) return;
    setSending(true);
    try {
      const r = await api.chatSend(department, projectId, body, model || null);
      setMessages((m) => [...m, r.user, r.assistant]);
      setText("");
      setPreview(null);
    } catch (e) {
      showToast(String(e), true);
    } finally {
      setSending(false);
    }
  };

  const room = DEPT_MAP[department];

  return (
    <div className="chat">
      <div className="chat-log" role="log" aria-live="polite">
        {messages.length === 0 && (
          <div className="chat-empty">
            <div className="eyebrow">{room?.name} chat</div>
            <p>
              {greeting ? greeting : projectName
                ? `Ask about ${projectName}. Answers use the project's real state, rules and history, and say when something is unknown.`
                : `Ask anything about ${room?.name ?? "this room"}. Select a project above to give the chat its context.`}
            </p>
            <div className="chat-suggest">
              {suggestions.map((s) => (
                <button key={s} className="btn small" onClick={() => setText(s)}>
                  {s}
                </button>
              ))}
            </div>
          </div>
        )}
        {messages.map((m) => (
          <MessageView key={m.id} m={m} progress={progress[m.id]} projectId={projectId} showToast={showToast} onReload={onReload} onOpenRoom={onOpenRoom} />
        ))}
        <div ref={endRef} />
      </div>

      <div className="chat-composer">
        {preview && !pending && <RoutePreview r={preview} />}
        <div className="chat-input-row">
          <textarea
            value={text}
            placeholder={projectName ? `Ask about ${projectName}…` : `Ask ${room?.name ?? "the room"}…`}
            onChange={(e) => setText(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.shiftKey) {
                e.preventDefault();
                send(text);
              }
            }}
            rows={2}
            aria-label="Message"
          />
          <button className="btn primary" disabled={!text.trim() || sending || pending} onClick={() => send(text)}>
            <Icon name="send" size={14} /> Send
          </button>
        </div>
        <div className="chat-meta">
          <label className="chat-model">
            Model
            <select value={model} onChange={(e) => setModel(e.target.value)} aria-label="Model">
              <option value="">Auto: best benchmarked local model</option>
              {models?.eligible.map((m) => (
                <option key={m.model} value={m.model}>
                  {m.model} ({m.locality === "local" ? "local" : "remote: context leaves this machine"}{m.mean_score != null ? `, score ${m.mean_score.toFixed(0)}` : ""})
                </option>
              ))}
              {models?.work_only && models.work_only.length > 0 && (
                <optgroup label="For recorded work only (context leaves this machine)">
                  {models.work_only.map((m) => (
                    <option key={m.model} value={m.model}>
                      {m.label}{m.billed ? " (uses your account)" : " (remote, free)"}
                    </option>
                  ))}
                </optgroup>
              )}
            </select>
          </label>
          <span className="chat-hint">
            {models && models.eligible.length === 0
              ? "No eligible model yet: run discovery and a benchmark in AI Lab."
              : "Auto stays on local models, free only, for chat answers. A clear work request (\"continue with Cuentacolores\") starts a recorded task in this room; its model is chosen separately and shown in the plan."}
          </span>
        </div>
      </div>
    </div>
  );
}

function RoutePreview({ r }: { r: ChatRoute }) {
  const to = DEPT_MAP[r.owner_department]?.name ?? r.owner_department;
  const first = r.models_considered[0];
  return (
    <div className="route-preview" aria-label="Routing preview">
      <span className="eyebrow">Will route to</span>
      <b>{to}</b>
      {r.handoff && <span className="tag warn">hand-off</span>}
      <span>{r.agent ? `${r.agent.name} (${r.agent.role})` : "no specialist registered"}</span>
      <span>{INTENT_LABEL[r.intent]}</span>
      <span>{first ? first.model : "no eligible model"}</span>
      <span>{r.context_used.length} context blocks</span>
    </div>
  );
}

function firstLine(s: string): string {
  const m = s.match(/next executable step[^\n]*\n+([^\n]+)/i);
  const line = (m ? m[1] : s.split("\n").find((l) => l.trim() && !l.startsWith("#")) ?? "").replace(/^[-*\d.\s]+/, "").replace(/\*\*/g, "");
  return line.slice(0, 120);
}

function MessageView({ m, progress, projectId, showToast, onReload, onOpenRoom }: { m: ChatMessage; progress?: string; projectId: string | null; showToast: (msg: string, error?: boolean) => void; onReload: () => Promise<void>; onOpenRoom?: (room: string, projectId: string | null) => void }) {
  const [open, setOpen] = useState(false);
  const [taskTitle, setTaskTitle] = useState<string | null>(null);
  const [made, setMade] = useState<string | null>(null);

  if (m.role === "user") {
    return (
      <div className="msg user">
        <div className="msg-who">You</div>
        <div className="msg-body">{m.content}</div>
      </div>
    );
  }
  const r = m.route;
  const who = r?.coordinator && r.handoff && r.agent ? `${r.coordinator.name} brings in ${r.agent.name} · ${r.agent.role}` : r?.agent ? `${r.agent.name} · ${r.agent.role}` : "Studio";
  const to = r ? DEPT_MAP[r.owner_department]?.name : "";

  return (
    <div className={`msg assistant ${m.status}`}>
      <div className="msg-who">
        {who}
        {to && <span className="msg-dept">{to}</span>}
        {m.model_ref && <span className="msg-model">{m.model_ref}</span>}
      </div>
      {m.status === "pending" ? (
        <div className="msg-body working">
          <span className="pixel-dots" aria-hidden="true">
            <i />
            <i />
            <i />
          </span>
          {progress || "working"}
        </div>
      ) : (
        <div className="msg-body">
          {m.status === "failed" && <div className="msg-fail">Not answered</div>}
          <Markdown text={m.content} />
        </div>
      )}
      {m.status !== "pending" && r && (
        <div className="msg-foot">
          <button className="btn ghost small" onClick={() => setOpen(!open)} aria-expanded={open}>
            {open ? "Hide routing" : "How this was routed"}
          </button>
          <span className="msg-usage">
            {m.usage_source === "measured"
              ? `${m.tokens_in ?? "?"} in / ${m.tokens_out ?? "?"} out tokens (measured)${m.cost != null ? `, cost ${m.cost}` : ""}`
              : "usage unavailable"}
            {m.wall_ms != null ? ` · ${(m.wall_ms / 1000).toFixed(1)} s` : ""}
          </span>
          {m.status === "done" && taskTitle === null && !made && (
            <button className="btn small" disabled={!projectId} title={projectId ? "" : "Select a project first"} onClick={() => setTaskTitle(firstLine(m.content))}>
              <Icon name="plus" size={12} /> Create task
            </button>
          )}
          {made && <span className="tag ok">task created</span>}
          {r.current_department === "studio" && r.handoff && onOpenRoom && DEPT_MAP[r.owner_department] && (
            <button className="btn small" onClick={() => onOpenRoom(r.owner_department, r.project_id)}>
              Open {DEPT_MAP[r.owner_department].name}
            </button>
          )}
        </div>
      )}
      {taskTitle !== null && (
        <div className="msg-task">
          <input value={taskTitle} onChange={(e) => setTaskTitle(e.target.value)} aria-label="Task title" />
          <button
            className="btn primary small"
            onClick={async () => {
              try {
                await api.chatMakeTask(m.id, taskTitle);
                setMade(taskTitle);
                setTaskTitle(null);
                await onReload();
                showToast("Task added to the backlog. Nothing was run.");
              } catch (e) {
                showToast(String(e), true);
              }
            }}
          >
            Add to backlog
          </button>
          <button className="btn small" onClick={() => setTaskTitle(null)}>
            Cancel
          </button>
        </div>
      )}
      {open && r && <RouteDetail r={r} m={m} />}
    </div>
  );
}

function RouteDetail({ r, m }: { r: ChatRoute; m: ChatMessage }) {
  const room = (id: string) => DEPT_MAP[id]?.name ?? id;
  const modelInfo = useMemo(() => r.model, [r.model]);
  return (
    <div className="route-detail">
      <dl>
        <dt>Intent</dt>
        <dd>{INTENT_LABEL[r.intent]}, {r.executable ? "executable" : "not executable from chat"}</dd>
        <dt>Room</dt>
        <dd>
          asked in {room(r.current_department)}, owned by {room(r.owner_department)}
          {r.handoff ? ` (matched: ${r.matched_keywords.join(", ")})` : ""}
        </dd>
        <dt>Agent</dt>
        <dd>{r.agent ? `${r.agent.name}, ${r.agent.role} (${r.agent.kind})` : "none registered for this room"}</dd>
        <dt>Skills</dt>
        <dd>{r.skills.length ? "" : "none invoked (no skills registry yet)"}</dd>
        <dt>Model</dt>
        <dd>
          {m.model_ref ?? "none answered"}
          {modelInfo?.attempts.map((a) => (
            <div key={a.model} className="route-bad">tried {a.model}: {a.error}</div>
          ))}
          {modelInfo?.skipped.map((s) => (
            <div key={s.model} className="route-bad">skipped {s.model}: {s.reason}</div>
          ))}
        </dd>
        <dt>Context</dt>
        <dd>
          {r.context_used.map((c, i) => (
            <div key={i}>
              <span className="tag">{c.kind}</span> {c.title} <span className="muted">{c.chars} chars</span>
            </div>
          ))}
        </dd>
        <dt>Tools</dt>
        <dd>
          {r.tools.length === 0 ? "none" : `${r.tools.length} known in the project (listed, not run by chat): ${r.tools.slice(0, 12).map((t) => t.name).join(", ")}`}
        </dd>
      </dl>
      {r.notes.map((n, i) => (
        <p key={i} className="route-note">{n}</p>
      ))}
    </div>
  );
}

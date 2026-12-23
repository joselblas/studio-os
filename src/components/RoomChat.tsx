import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { listen } from "@tauri-apps/api/event";
import { AskBar, Character } from "../vendor/ai-core-ui";
import { api } from "../api";
import { DEPT_MAP } from "../studio/departments";
import { useAskRequests, useStudio } from "../studio-context";
import type { ChatMessage, ChatModels, ChatRoute } from "../types";
import { Icon } from "./Icon";
import { JobCard } from "./JobCard";
import { Markdown } from "./Markdown";
import { AllowExecutors, ModelChoice, type Needs } from "./ModelChoice";

interface Props {
  department: string;
  projectId: string | null;
  projectName?: string | null;
  placeholder: string;
  suggestions: string[];
  /** What the empty conversation shows above the suggestions. */
  welcome?: ReactNode;
  autoFocus?: boolean;
}

/** A conversation where asking is enough: the studio does it, shows who is on it and brings it back here. */
export function RoomChat({ department, projectId, placeholder, suggestions, welcome, autoFocus }: Props) {
  const { toast, data } = useStudio();
  const [threadId, setThreadId] = useState<string | null>(null);
  const [messages, setMessages] = useState<ChatMessage[] | null>(null);
  const [progress, setProgress] = useState<Record<string, string>>({});
  const [model, setModel] = useState("");
  const bar = useRef<{ fill: (t: string) => void; focus: () => void }>(null);
  const log = useRef<HTMLDivElement>(null);
  const pinned = useRef(true);
  const lastTop = useRef(0);
  useAskRequests((t) => bar.current?.fill(t), true);

  const load = useCallback(async () => {
    const t = await api.chatThread(department, projectId);
    setThreadId(t.thread_id);
    setMessages(t.messages);
  }, [department, projectId]);
  useEffect(() => {
    setMessages(null);
    pinned.current = true;
    load().catch((e) => { setMessages([]); toast(String(e), true); });
  }, [load, toast]);

  useEffect(() => {
    const un = listen<{ thread_id: string; message_id: string; status: string; progress: string }>("chat://update", (ev) => {
      const u = ev.payload;
      if (u.thread_id !== threadId) return;
      if (u.status === "pending") setProgress((p) => ({ ...p, [u.message_id]: u.progress }));
      else void load();
    });
    return () => { un.then((f) => f()); };
  }, [threadId, load]);

  // Stay at the end while it grows, unless the person scrolled up to read.
  useEffect(() => {
    const el = log.current;
    if (!el) return;
    const ro = new ResizeObserver(() => { if (pinned.current) el.scrollTop = el.scrollHeight; });
    ro.observe(el);
    if (el.firstElementChild) ro.observe(el.firstElementChild);
    return () => ro.disconnect();
  }, [messages === null]);

  const send = async (text: string) => {
    pinned.current = true;
    const temp: ChatMessage = { id: `temp-${Date.now()}`, thread_id: "", role: "user", content: text, route: null, status: "done", model_ref: null, tokens_in: null, tokens_out: null, cost: null, usage_source: "unavailable", wall_ms: null, error: null, created_at: "" };
    setMessages((m) => [...(m ?? []), temp]);
    try {
      const r = await api.chatSend(department, projectId, text, model || null);
      setMessages((m) => [...(m ?? []).filter((x) => x.id !== temp.id && x.id !== r.user.id && x.id !== r.assistant.id), r.user, r.assistant]);
    } catch (e) {
      setMessages((m) => (m ?? []).filter((x) => x.id !== temp.id));
      toast(String(e), true);
      throw e;
    }
  };

  const cards = messages?.flatMap((m) => ((m.route as Route | null)?.jobs ?? []).flatMap((j) => (j.execution_id ? [j.execution_id] : []))) ?? [];
  const nora = data.agents.find((a) => a.lead_of === department) ?? data.agents.find((a) => a.lead_of === "studio");
  return (
    <div className="chat">
      <div className="chat-log" ref={log} role="log" aria-live="polite" onScroll={(e) => {
        // Only the person moving up lets go of the end; the page growing does not.
        const el = e.currentTarget, up = el.scrollTop < lastTop.current - 1;
        lastTop.current = el.scrollTop;
        if (el.scrollHeight - el.scrollTop - el.clientHeight < 60) pinned.current = true;
        else if (up) pinned.current = false;
      }}>
        <div className="chat-flow">
          {messages?.length === 0 && (
            <div className="chat-start">
              {nora && <Character id={nora.id} color={nora.color} mode="idle" size={5} bubble={false} />}
              {welcome}
              <div className="chat-suggest">{suggestions.map((s) => <button key={s} className="suggest" onClick={() => bar.current?.fill(s)}>{s}</button>)}</div>
            </div>
          )}
          {messages?.map((m) => <Message key={m.id} m={m} progress={progress[m.id]} onChanged={load} onAgain={send} previous={messages} cards={cards} />)}
        </div>
      </div>
      <div className="chat-composer">
        <AskBar handle={bar} placeholder={placeholder} onSend={send} autoFocus={autoFocus} tools={<ModelPicker value={model} onChange={setModel} />} hint="Enter to send. Ask for several things at once if you like." />
      </div>
    </div>
  );
}

function ModelPicker({ value, onChange }: { value: string; onChange: (m: string) => void }) {
  const [models, setModels] = useState<ChatModels | null>(null);
  const load = () => api.chatModels().then(setModels).catch(() => {});
  return (
    <select className="model-pick" value={value} onFocus={load} onPointerDown={load} onChange={(e) => onChange(e.target.value)} aria-label="Model" title="Auto picks for each task. It stays on this Mac unless the task needs more.">
      <option value="">Auto</option>
      {models?.eligible.map((m) => <option key={m.model} value={m.model}>{m.model}{m.locality === "local" ? "" : " (remote)"}</option>)}
      {!!models?.work_only?.length && <optgroup label="For work, remote">{models.work_only.map((m) => <option key={m.model} value={m.model}>{m.label}{m.billed ? " (your account)" : ""}</option>)}</optgroup>}
    </select>
  );
}

interface Done { kind: string; label: string; undo: unknown; undone?: boolean }
interface Job { title: string; agent: string; execution_id?: string; needs?: Needs | null; allow?: boolean; order?: { playbook?: string } }
type Route = ChatRoute & { actions?: Done[]; jobs?: Job[]; allow?: boolean; conductor?: boolean };

const KIND_ICON: Record<string, string> = { task: "check", project: "projects", client: "user", event: "calendar", idea: "ideas", memory: "inbox", mode: "control" };

function Message({ m, progress, onChanged, onAgain, previous, cards }: { m: ChatMessage; progress?: string; onChanged: () => Promise<void>; onAgain: (t: string) => Promise<void>; previous: ChatMessage[]; cards: string[] }) {
  const { data, toast, reload, reloadExecs, go } = useStudio();
  const [open, setOpen] = useState(false);
  if (m.role === "user") return <div className="msg user"><div className="msg-body">{m.content}</div></div>;

  const r = m.route as Route | null;
  const agent = r?.conductor ? data.agents.find((a) => a.lead_of === "studio") : data.agents.find((a) => a.id === r?.agent?.id);
  const undo = async (i: number) => {
    try { await api.conductorUndo(m.id, i); await onChanged(); await reload(); } catch (e) { toast(String(e), true); }
  };
  const start = async (i: number, model: string | null) => {
    try {
      const v = await api.conductorStart(m.id, i, model);
      reloadExecs();
      await onChanged();
      if (v?.needs_model_approval) toast("One more choice below.");
    } catch (e) { toast(String(e), true); }
  };
  const asked = () => { const i = previous.findIndex((x) => x.id === m.id); return previous.slice(0, i).reverse().find((x) => x.role === "user")?.content ?? ""; };

  return (
    <div className={`msg assistant ${m.status}`}>
      <Character id={agent?.id ?? "agent-nora"} color={agent?.color ?? "#2350e8"} mode={m.status === "pending" ? "thinking" : "idle"} size={2} />
      <div className="msg-main">
        <div className="msg-who">{agent?.name ?? "Studio"}{r?.handoff && !r.conductor && DEPT_MAP[r.owner_department] && <span>{DEPT_MAP[r.owner_department].name}</span>}</div>
        {m.status === "pending" ? <div className="msg-wait">{friendly(progress)}</div> : <Markdown text={m.content} />}

        {!!r?.actions?.length && (
          <ul className="did">
            {r.actions.map((a, i) => (
              <li key={i} data-undone={a.undone ? "" : undefined}>
                <Icon name={KIND_ICON[a.kind] ?? "check"} size={15} /><span>{a.label}</span>
                {a.undone ? <em>undone</em> : a.undo != null && <button onClick={() => undo(i)}>Undo</button>}
              </li>
            ))}
          </ul>
        )}
        {r?.jobs?.map((j, i) =>
          j.execution_id ? <JobCard key={j.execution_id} id={j.execution_id} others={cards} />
            : j.needs ? <ModelChoice key={i} needs={j.needs} onPick={(model) => start(i, model)} />
              : j.allow ? <AllowExecutors key={i} only={j.order?.playbook === "code.change" ? "exec:claude-code" : undefined} onAllowed={j.order?.playbook === "code.change" ? () => void start(i, null) : undefined} again={() => void start(i, null)} againLabel="Start now" /> : null
        )}
        {r?.allow && m.status === "failed" && <AllowExecutors again={() => void onAgain(asked())} againLabel="Ask again" />}

        {m.status === "done" && r && !r.conductor && !r.jobs && (
          <div className="msg-foot">
            <button onClick={() => navigator.clipboard.writeText(m.content).then(() => toast("Copied"), () => {})}>Copy</button>
            {r.current_department === "studio" && r.handoff && DEPT_MAP[r.owner_department] && <button onClick={() => go(r.owner_department, r.project_id)}>Open {DEPT_MAP[r.owner_department].name}</button>}
            <button onClick={() => setOpen(!open)} aria-expanded={open}>{open ? "Hide details" : "Details"}</button>
          </div>
        )}
        {open && r && <RouteDetail r={r} m={m} />}
      </div>
    </div>
  );
}

function friendly(p?: string): string {
  if (!p || p === "preparing context") return "Looking at what we know…";
  return p.includes("asking") ? "Thinking…" : "Writing…";
}

function RouteDetail({ r, m }: { r: ChatRoute; m: ChatMessage }) {
  return (
    <div className="route-detail">
      <p>
        {m.model_ref ? `Answered by ${m.model_ref}` : "No model answered"}
        {m.wall_ms != null ? ` in ${(m.wall_ms / 1000).toFixed(1)} s` : ""}
        {m.usage_source === "measured" ? `, ${m.tokens_in ?? "?"} tokens in and ${m.tokens_out ?? "?"} out (measured)` : ""}.
      </p>
      {r.model?.attempts.map((a) => <p key={a.model} className="route-bad">Tried {a.model}: {a.error}</p>)}
      {r.model?.skipped.map((s) => <p key={s.model} className="route-bad">Skipped {s.model}: {s.reason}</p>)}
      <p>It used: {r.context_used.map((c) => c.title).join(", ") || "nothing"}.</p>
      {r.notes.map((n) => <p key={n}>{n}</p>)}
    </div>
  );
}

import { useEffect, useMemo, useState } from "react";
import { api } from "../api";
import type {
  AgentSession,
  Artifact,
  TimelineEvent,
  TaskStatus,
} from "../workspace-contract";
import { Icon } from "../components/Icon";

interface Props {
  onNavigate?: (view: string) => void;
}

const STATUS_LABEL: Record<TaskStatus, string> = {
  backlog: "Backlog",
  assigned: "Assigned",
  running: "Running",
  waiting_input: "Waiting for input",
  awaiting_approval: "Awaiting approval",
  review: "In review",
  done: "Completed",
  failed: "Failed",
  interrupted: "Interrupted",
  resumable: "Resumable",
};

const STATUS_COLOR: Record<TaskStatus, string> = {
  backlog: "var(--text-dim)",
  assigned: "var(--st-plan)",
  running: "var(--st-ok)",
  waiting_input: "var(--st-warn)",
  awaiting_approval: "var(--signal)",
  review: "var(--st-warn)",
  done: "var(--st-idle)",
  failed: "var(--st-bad)",
  interrupted: "var(--st-idle)",
  resumable: "var(--st-warn)",
};

function formatTimestamp(ts: string): string {
  try {
    const d = new Date(ts);
    return d.toLocaleString([], {
      month: "short",
      day: "numeric",
      hour: "2-digit",
      minute: "2-digit",
    });
  } catch {
    return ts;
  }
}

function TimelineItem({ event }: { event: TimelineEvent }) {
  const [expanded, setExpanded] = useState(false);
  const isError = event.severity === "error";
  const isWarning = event.severity === "warning";

  return (
    <div
      style={{
        padding: "8px 12px",
        borderLeft: `3px solid ${isError ? "var(--st-bad)" : isWarning ? "var(--st-warn)" : "var(--border)"}`,
        marginBottom: 4,
        background: expanded ? "var(--bg-hover)" : "transparent",
        cursor: event.details ? "pointer" : "default",
        borderRadius: 4,
      }}
      onClick={() => event.details && setExpanded(!expanded)}
    >
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
        <span style={{ fontSize: 13, fontWeight: 500 }}>{event.summary || event.type}</span>
        <span style={{ fontSize: 11, color: "var(--text-dim)" }}>
          {formatTimestamp(event.timestamp)}
        </span>
      </div>
      {expanded && event.details && (
        <pre
          style={{
            marginTop: 8,
            fontSize: 11,
            background: "var(--bg-code)",
            padding: 8,
            borderRadius: 4,
            overflow: "auto",
          }}
        >
          {JSON.stringify(event.details, null, 2)}
        </pre>
      )}
    </div>
  );
}

function ArtifactViewer({ artifact }: { artifact: Artifact }) {
  const content = artifact.content_ref?.value || "";

  if (artifact.kind === "markdown") {
    // Simple markdown rendering — in a real app, use a markdown parser
    return (
      <div
        style={{
          padding: 24,
          fontFamily: "var(--font-body)",
          lineHeight: 1.7,
          maxWidth: 800,
          margin: "0 auto",
        }}
        dangerouslySetInnerHTML={{
          __html: content
            .replace(/^# (.+)$/gm, '<h1 style="font-size:24px;margin:24px 0 12px">$1</h1>')
            .replace(/^## (.+)$/gm, '<h2 style="font-size:20px;margin:20px 0 10px">$1</h2>')
            .replace(/^### (.+)$/gm, '<h3 style="font-size:16px;margin:16px 0 8px">$1</h3>')
            .replace(/\*\*(.+?)\*\*/g, "<strong>$1</strong>")
            .replace(/\*(.+?)\*/g, "<em>$1</em>")
            .replace(/^- (.+)$/gm, '<li style="margin:4px 0">$1</li>')
            .replace(/(<li>.*<\/li>)/s, "<ul>$1</ul>")
            .replace(/\n\n/g, "</p><p>")
            .replace(/^(?!<[hul])/gm, "<p>")
            .replace(/(?<!>)$/gm, "</p>"),
        }}
      />
    );
  }

  if (artifact.kind === "code" || artifact.kind === "json") {
    return (
      <pre
        style={{
          padding: 24,
          fontFamily: "var(--font-mono)",
          fontSize: 13,
          background: "var(--bg-code)",
          margin: 0,
          overflow: "auto",
          height: "100%",
        }}
      >
        {content}
      </pre>
    );
  }

  // Fallback: plain text
  return (
    <div style={{ padding: 24, fontFamily: "var(--font-body)", whiteSpace: "pre-wrap" }}>
      {content}
    </div>
  );
}

export function WorkspaceView({ onNavigate }: Props) {
  const [sessions, setSessions] = useState<AgentSession[]>([]);
  const [selectedSessionId, setSelectedSessionId] = useState<string | null>(null);
  const [selectedArtifactId, setSelectedArtifactId] = useState<string | null>(null);
  const [sidebarOpen, setSidebarOpen] = useState(true);
  const [sidebarWidth, setSidebarWidth] = useState(320);
  const [isResizing, setIsResizing] = useState(false);
  const [activeTab, setActiveTab] = useState<"output" | "timeline" | "artifacts">("output");
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  // Load sessions from the backend
  useEffect(() => {
    api
      .getWorkspaceSessions()
      .then((data) => {
        setSessions(data);
        if (data.length > 0 && !selectedSessionId) {
          setSelectedSessionId(data[0].id);
        }
        setLoading(false);
      })
      .catch((e) => {
        setError(String(e));
        setLoading(false);
      });
  }, []);

  const selectedSession = useMemo(
    () => sessions.find((s) => s.id === selectedSessionId) || null,
    [sessions, selectedSessionId]
  );

  const selectedArtifact = useMemo(() => {
    if (!selectedSession || !selectedArtifactId) return null;
    return selectedSession.artifacts.find((a) => a.id === selectedArtifactId) || null;
  }, [selectedSession, selectedArtifactId]);

  // Auto-select first artifact when session changes
  useEffect(() => {
    if (selectedSession && selectedSession.artifacts.length > 0 && !selectedArtifactId) {
      setSelectedArtifactId(selectedSession.artifacts[0].id);
    }
  }, [selectedSession, selectedArtifactId]);

  const pendingApprovals = useMemo(() => {
    if (!selectedSession) return [];
    return selectedSession.approval_requests.filter((r) => r.status === "pending");
  }, [selectedSession]);

  // Sidebar resize handler
  useEffect(() => {
    if (!isResizing) return;
    const onMouseMove = (e: MouseEvent) => {
      const newWidth = e.clientX - 240; // 240px for nav sidebar
      if (newWidth >= 240 && newWidth <= 480) {
        setSidebarWidth(newWidth);
      }
    };
    const onMouseUp = () => setIsResizing(false);
    document.addEventListener("mousemove", onMouseMove);
    document.addEventListener("mouseup", onMouseUp);
    return () => {
      document.removeEventListener("mousemove", onMouseMove);
      document.removeEventListener("mouseup", onMouseUp);
    };
  }, [isResizing]);

  if (loading) {
    return (
      <div className="view">
        <div style={{ padding: 40, textAlign: "center", color: "var(--text-dim)" }}>
          Loading workspace sessions…
        </div>
      </div>
    );
  }

  if (error) {
    return (
      <div className="view">
        <div style={{ padding: 40, color: "var(--error)" }}>Error: {error}</div>
      </div>
    );
  }

  if (sessions.length === 0) {
    return (
      <div className="view">
        <div className="view-header">
          <div>
            <div className="view-title">Agent Workspace</div>
            <div className="view-subtitle">No agent sessions found</div>
          </div>
        </div>
        <div style={{ padding: 40, textAlign: "center", color: "var(--text-dim)" }}>
          <p>Run an agent task to see workspace sessions here.</p>
          <button className="btn" onClick={() => onNavigate?.("tasks")}>
            Go to Tasks
          </button>
        </div>
      </div>
    );
  }

  return (
    <div
      className="view"
      style={{ display: "flex", flexDirection: "column", height: "100%", padding: 0 }}
    >
      {/* Header */}
      <div
        className="view-header"
        style={{ borderBottom: "1px solid var(--border)", padding: "12px 20px" }}
      >
        <div style={{ display: "flex", alignItems: "center", gap: 12 }}>
          <button
            className="btn btn-ghost"
            onClick={() => setSidebarOpen(!sidebarOpen)}
            title={sidebarOpen ? "Hide sidebar" : "Show sidebar"}
          >
            <Icon name={sidebarOpen ? "panel-left-close" : "panel-left-open"} size={18} />
          </button>
          <div>
            <div className="view-title" style={{ fontSize: 18 }}>
              Agent Workspace
            </div>
            <div className="view-subtitle" style={{ fontSize: 12 }}>
              {sessions.length} session{sessions.length !== 1 ? "s" : ""} ·{" "}
              {sessions.filter((s) => s.status === "running").length} running
            </div>
          </div>
        </div>
      </div>

      {/* Main content area */}
      <div style={{ display: "flex", flex: 1, overflow: "hidden" }}>
        {/* Sidebar */}
        {sidebarOpen && (
          <div
            style={{
              width: sidebarWidth,
              minWidth: 240,
              maxWidth: 480,
              borderRight: "1px solid var(--border)",
              display: "flex",
              flexDirection: "column",
              background: "var(--bg-panel)",
              position: "relative",
            }}
          >
            {/* Resize handle */}
            <div
              onMouseDown={() => setIsResizing(true)}
              style={{
                position: "absolute",
                right: -3,
                top: 0,
                bottom: 0,
                width: 6,
                cursor: "col-resize",
                zIndex: 10,
              }}
            />
            {/* Session list */}
            <div
              style={{
                padding: "12px 16px",
                borderBottom: "1px solid var(--border)",
                fontSize: 12,
                fontWeight: 600,
                color: "var(--text-dim)",
                textTransform: "uppercase",
                letterSpacing: 0.5,
              }}
            >
              Sessions
            </div>
            <div style={{ flex: 1, overflow: "auto" }}>
              {sessions.map((session) => {
                const isSelected = session.id === selectedSessionId;
                return (
                  <div
                    key={session.id}
                    onClick={() => {
                      setSelectedSessionId(session.id);
                      setSelectedArtifactId(null);
                    }}
                    style={{
                      padding: "12px 16px",
                      borderBottom: "1px solid var(--border)",
                      cursor: "pointer",
                      background: isSelected ? "var(--bg-hover)" : "transparent",
                      borderLeft: isSelected
                        ? `3px solid ${session.agent.color || "var(--accent)"}`
                        : "3px solid transparent",
                    }}
                  >
                    <div style={{ display: "flex", alignItems: "center", gap: 8, marginBottom: 4 }}>
                      <span
                        style={{
                          width: 24,
                          height: 24,
                          borderRadius: "50%",
                          background: session.agent.color || "var(--accent)",
                          display: "flex",
                          alignItems: "center",
                          justifyContent: "center",
                          fontSize: 11,
                          fontWeight: 700,
                          color: "white",
                        }}
                      >
                        {session.agent.name.slice(0, 1)}
                      </span>
                      <span style={{ fontWeight: 600, fontSize: 13 }}>{session.agent.name}</span>
                      <span
                        style={{
                          fontSize: 10,
                          padding: "2px 6px",
                          borderRadius: 4,
                          background: STATUS_COLOR[session.status] + "20",
                          color: STATUS_COLOR[session.status],
                        }}
                      >
                        {STATUS_LABEL[session.status]}
                      </span>
                    </div>
                    <div
                      style={{
                        fontSize: 12,
                        color: "var(--text-dim)",
                        overflow: "hidden",
                        textOverflow: "ellipsis",
                        whiteSpace: "nowrap",
                      }}
                    >
                      {session.task.title}
                    </div>
                    <div style={{ fontSize: 10, color: "var(--text-dim)", marginTop: 4 }}>
                      {formatTimestamp(session.started_at)}
                    </div>
                  </div>
                );
              })}
            </div>

            {/* Selected session details */}
            {selectedSession && (
              <div
                style={{
                  borderTop: "1px solid var(--border)",
                  padding: 16,
                  maxHeight: "40%",
                  overflow: "auto",
                }}
              >
                <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 8 }}>
                  {selectedSession.agent.name} · {selectedSession.task.title}
                </div>
                {selectedSession.summary?.current_status && (
                  <div style={{ fontSize: 12, color: "var(--text-dim)", marginBottom: 8 }}>
                    {selectedSession.summary.current_status}
                  </div>
                )}
                {pendingApprovals.length > 0 && (
                  <div
                    style={{
                      padding: 8,
                      background: "var(--signal-wash)",
                      border: "1px solid var(--signal)",
                      borderRadius: 6,
                      marginBottom: 8,
                    }}
                  >
                    <div style={{ fontSize: 12, fontWeight: 600, color: "var(--signal-strong)" }}>
                      {pendingApprovals.length} approval(s) pending
                    </div>
                  </div>
                )}
              </div>
            )}
          </div>
        )}

        {/* Main content */}
        <div style={{ flex: 1, display: "flex", flexDirection: "column", overflow: "hidden" }}>
          {selectedSession ? (
            <>
              {/* Tab bar */}
              <div
                style={{
                  display: "flex",
                  borderBottom: "1px solid var(--border)",
                  padding: "0 16px",
                  gap: 4,
                }}
              >
                {(["output", "timeline", "artifacts"] as const).map((tab) => (
                  <button
                    key={tab}
                    onClick={() => setActiveTab(tab)}
                    style={{
                      padding: "12px 16px",
                      fontSize: 13,
                      fontWeight: activeTab === tab ? 600 : 400,
                      color: activeTab === tab ? "var(--text)" : "var(--text-dim)",
                      borderBottom: activeTab === tab ? "2px solid var(--accent)" : "2px solid transparent",
                      background: "none",
                      border: "none",
                      cursor: "pointer",
                      textTransform: "capitalize",
                    }}
                  >
                    {tab}
                    {tab === "artifacts" && selectedSession.artifacts.length > 0 && (
                      <span
                        style={{
                          marginLeft: 6,
                          fontSize: 10,
                          background: "var(--bg-hover)",
                          padding: "2px 6px",
                          borderRadius: 4,
                        }}
                      >
                        {selectedSession.artifacts.length}
                      </span>
                    )}
                  </button>
                ))}
              </div>

              {/* Tab content */}
              <div style={{ flex: 1, overflow: "auto" }}>
                {activeTab === "output" && (
                  <div style={{ height: "100%" }}>
                    {selectedArtifact ? (
                      <>
                        <div
                          style={{
                            padding: "12px 24px",
                            borderBottom: "1px solid var(--border)",
                            display: "flex",
                            alignItems: "center",
                            justifyContent: "space-between",
                          }}
                        >
                          <div>
                            <div style={{ fontWeight: 600, fontSize: 14 }}>
                              {selectedArtifact.title}
                            </div>
                            <div style={{ fontSize: 12, color: "var(--text-dim)" }}>
                              {selectedArtifact.kind} · by {selectedArtifact.created_by} ·{" "}
                              {formatTimestamp(selectedArtifact.created_at)}
                            </div>
                          </div>
                        </div>
                        <div style={{ height: "calc(100% - 60px)", overflow: "auto" }}>
                          <ArtifactViewer artifact={selectedArtifact} />
                        </div>
                      </>
                    ) : selectedSession.artifacts.length > 0 ? (
                      <div style={{ padding: 24 }}>
                        <div style={{ fontSize: 13, fontWeight: 600, marginBottom: 12 }}>
                          Select an artifact:
                        </div>
                        {selectedSession.artifacts.map((artifact) => (
                          <div
                            key={artifact.id}
                            onClick={() => setSelectedArtifactId(artifact.id)}
                            style={{
                              padding: 12,
                              border: "1px solid var(--border)",
                              borderRadius: 6,
                              marginBottom: 8,
                              cursor: "pointer",
                            }}
                          >
                            <div style={{ fontWeight: 500 }}>{artifact.title}</div>
                            <div style={{ fontSize: 12, color: "var(--text-dim)" }}>
                              {artifact.kind} · {formatTimestamp(artifact.created_at)}
                            </div>
                          </div>
                        ))}
                      </div>
                    ) : (
                      <div
                        style={{
                          padding: 40,
                          textAlign: "center",
                          color: "var(--text-dim)",
                        }}
                      >
                        No artifacts produced yet.
                      </div>
                    )}
                  </div>
                )}

                {activeTab === "timeline" && (
                  <div style={{ padding: 16 }}>
                    <div style={{ fontSize: 13, fontWeight: 600, marginBottom: 12 }}>
                      Timeline ({selectedSession.timeline.length} events)
                    </div>
                    {selectedSession.timeline.length === 0 ? (
                      <div style={{ color: "var(--text-dim)", fontSize: 13 }}>
                        No timeline events recorded.
                      </div>
                    ) : (
                      selectedSession.timeline.map((event) => (
                        <TimelineItem key={event.id} event={event} />
                      ))
                    )}
                  </div>
                )}

                {activeTab === "artifacts" && (
                  <div style={{ padding: 16 }}>
                    <div style={{ fontSize: 13, fontWeight: 600, marginBottom: 12 }}>
                      Artifacts ({selectedSession.artifacts.length})
                    </div>
                    {selectedSession.artifacts.length === 0 ? (
                      <div style={{ color: "var(--text-dim)", fontSize: 13 }}>
                        No artifacts produced yet.
                      </div>
                    ) : (
                      selectedSession.artifacts.map((artifact) => (
                        <div
                          key={artifact.id}
                          onClick={() => {
                            setSelectedArtifactId(artifact.id);
                            setActiveTab("output");
                          }}
                          style={{
                            padding: 12,
                            border: "1px solid var(--border)",
                            borderRadius: 6,
                            marginBottom: 8,
                            cursor: "pointer",
                          }}
                        >
                          <div style={{ fontWeight: 500 }}>{artifact.title}</div>
                          <div style={{ fontSize: 12, color: "var(--text-dim)", marginTop: 4 }}>
                            {artifact.kind} · {formatTimestamp(artifact.created_at)}
                            {artifact.size_bytes &&
                              ` · ${(artifact.size_bytes / 1024).toFixed(1)} KB`}
                          </div>
                        </div>
                      ))
                    )}
                  </div>
                )}
              </div>
            </>
          ) : (
            <div
              style={{
                padding: 40,
                textAlign: "center",
                color: "var(--text-dim)",
                display: "flex",
                alignItems: "center",
                justifyContent: "center",
                height: "100%",
              }}
            >
              Select a session from the sidebar to view details.
            </div>
          )}
        </div>
      </div>
    </div>
  );
}

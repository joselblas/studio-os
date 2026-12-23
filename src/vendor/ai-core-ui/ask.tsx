import { useEffect, useImperativeHandle, useRef, useState, type ReactNode, type Ref } from "react";

export interface AskBarProps {
  placeholder: string;
  onSend: (text: string) => void | Promise<void>;
  /** Extra controls on the left of the bottom row. */
  tools?: ReactNode;
  hint?: ReactNode;
  sendLabel?: string;
  autoFocus?: boolean;
  handle?: Ref<{ fill: (text: string) => void; focus: () => void }>;
}

/** The one input of the app. It never locks: work goes on in the background while you keep asking. */
export function AskBar({ placeholder, onSend, tools, hint, sendLabel = "Send", autoFocus, handle }: AskBarProps) {
  const [text, setText] = useState("");
  const box = useRef<HTMLTextAreaElement>(null);
  const last = useRef("");
  useImperativeHandle(handle, () => ({
    fill: (t: string) => {
      setText(t);
      requestAnimationFrame(() => {
        const el = box.current;
        if (!el) return;
        el.focus();
        // "Create a project called |": the cursor waits where the person continues.
        el.setSelectionRange(t.length, t.length);
      });
    },
    focus: () => box.current?.focus(),
  }), []);
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, 220)}px`;
  }, [text]);
  const send = async () => {
    const t = text.trim();
    if (!t) return;
    last.current = t;
    setText("");
    try {
      await onSend(t);
    } catch {
      setText((cur) => cur || t); // never lose what the person wrote
    }
  };
  return (
    <div className="aic-ask">
      <textarea
        ref={box}
        rows={1}
        value={text}
        placeholder={placeholder}
        aria-label={placeholder}
        autoFocus={autoFocus}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
            e.preventDefault();
            void send();
          } else if (e.key === "ArrowUp" && !text && last.current) {
            e.preventDefault();
            setText(last.current);
          }
        }}
      />
      <div className="aic-ask-row">
        {tools}
        <span className="aic-ask-hint">{hint}</span>
        <button className="aic-ask-send" disabled={!text.trim()} onClick={() => void send()} aria-label={sendLabel}>
          <svg width="16" height="16" viewBox="0 0 16 16" shapeRendering="crispEdges" aria-hidden="true"><path fill="currentColor" d="M7 2h2v1h1v1h1v1h1v1h1v2h-2V7h-1V6H9v8H7V6H6v1H5v1H3V6h1V5h1V4h1V3h1z" /></svg>
        </button>
      </div>
    </div>
  );
}

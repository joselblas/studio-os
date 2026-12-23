import { useCallback, useEffect, useRef, useState } from "react";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";

export type UpdateState = { k: "idle" | "checking" | "uptodate" | "ready" } | { k: "downloading"; done: number; total: number | null } | { k: "error"; msg: string };

function explain(e: unknown): string {
  const m = String(e);
  if (/signature|minisign|verif/i.test(m)) return "The downloaded version failed its signature check, so it was not installed.";
  if (/fetch|network|request|connect|dns|status code|404|release json/i.test(m)) return "Could not reach the update server. Try again when you are online.";
  return m;
}

/** One update state for the whole app: the menu shows it, Settings installs it. */
export function useUpdate(auto: boolean) {
  const [available, setAvailable] = useState<Update | null>(null);
  const [state, setState] = useState<UpdateState>({ k: "idle" });
  const looked = useRef(false);
  const look = useCallback(async (quiet = false) => {
    if (!quiet) setState({ k: "checking" });
    try {
      const u = await check();
      setAvailable(u);
      setState({ k: u ? "idle" : quiet ? "idle" : "uptodate" });
    } catch (e) {
      setState(quiet ? { k: "idle" } : { k: "error", msg: explain(e) });
    }
  }, []);
  useEffect(() => {
    if (!auto || looked.current) return;
    looked.current = true;
    void look(true);
  }, [auto, look]);
  const install = async () => {
    if (!available) return;
    let total: number | null = null;
    let done = 0;
    setState({ k: "downloading", done, total });
    try {
      await available.downloadAndInstall((ev) => {
        if (ev.event === "Started") total = ev.data.contentLength ?? null;
        if (ev.event === "Progress") done += ev.data.chunkLength;
        setState({ k: "downloading", done, total });
      });
      setState({ k: "ready" });
    } catch (e) {
      setState({ k: "error", msg: explain(e) });
    }
  };
  return { available, state, look: () => look(false), install, restart: relaunch };
}
export type Updates = ReturnType<typeof useUpdate>;

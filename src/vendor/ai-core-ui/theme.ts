import { useCallback, useEffect, useState } from "react";

export type ThemeChoice = "light" | "dark" | "system";

export function resolveTheme(choice: ThemeChoice, systemDark: boolean): "light" | "dark" {
  return choice === "system" ? (systemDark ? "dark" : "light") : choice;
}

/** Sets data-theme on <html>. Until the person chooses, `initial` decides. */
export function useTheme(key: string, initial: ThemeChoice = "system") {
  const read = (): ThemeChoice => {
    try {
      const v = localStorage.getItem(key);
      return v === "light" || v === "dark" || v === "system" ? v : initial;
    } catch {
      return initial;
    }
  };
  const [choice, setChoice] = useState<ThemeChoice>(read);
  const [systemDark, setSystemDark] = useState(() => window.matchMedia("(prefers-color-scheme: dark)").matches);
  useEffect(() => {
    const m = window.matchMedia("(prefers-color-scheme: dark)");
    const f = () => setSystemDark(m.matches);
    m.addEventListener("change", f);
    return () => m.removeEventListener("change", f);
  }, []);
  const theme = resolveTheme(choice, systemDark);
  useEffect(() => {
    document.documentElement.dataset.theme = theme;
  }, [theme]);
  const set = useCallback((c: ThemeChoice) => {
    setChoice(c);
    try { localStorage.setItem(key, c); } catch { /* the choice lasts for this window */ }
  }, [key]);
  return { theme, choice, set, toggle: () => set(theme === "dark" ? "light" : "dark") };
}

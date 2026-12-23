import { useEffect, useState } from "react";
import { api } from "../api";

export function Shot({ path }: { path: string }) {
  const [src, setSrc] = useState<string | null>(null);
  useEffect(() => {
    api.execScreenshot(path).then((b) => setSrc(`data:image/png;base64,${b}`)).catch(() => setSrc(null));
  }, [path]);
  return src ? <img className="work-shot" src={src} alt="Screenshot evidence" /> : <span className="cap-ev">Screenshot not readable</span>;
}

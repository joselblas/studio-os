interface IconProps {
  name: string;
  className?: string;
  size?: number;
}

const PATHS: Record<string, string> = {
  studio:
    "M3 10.5 12 4l9 6.5V20a1 1 0 0 1-1 1h-5v-6h-6v6H4a1 1 0 0 1-1-1v-9.5Z",
  projects:
    "M3 6a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6Z",
  tasks:
    "M4 6h16M4 12h16M4 18h10M17.5 16.5l2 2 3.5-3.5",
  agents:
    "M12 3a4 4 0 0 1 4 4v1h1a3 3 0 0 1 3 3v3a5 5 0 0 1-5 5H9a5 5 0 0 1-5-5v-3a3 3 0 0 1 3-3h1V7a4 4 0 0 1 4-4Zm-2.5 8a1.5 1.5 0 1 0 0 3 1.5 1.5 0 0 0 0-3Zm5 0a1.5 1.5 0 1 0 0 3 1.5 1.5 0 0 0 0-3Z",
  control:
    "M4 20V10m6 10V4m6 16v-7m4 7H2",
  clients:
    "M16 11a4 4 0 1 0-8 0M12 3a4 4 0 0 1 4 4m-4-4a4 4 0 0 0-4 4m8 10a4 4 0 0 0-8 0m12 4v-1a4 4 0 0 0-4-4H8a4 4 0 0 0-4 4v1h16Z",
  calendar:
    "M5 5h14a1 1 0 0 1 1 1v13a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1Zm3-3v4m8-4v4M4 10h16",
  ideas:
    "M9 18h6m-5 3h4M12 3a6 6 0 0 1 3.6 10.8c-.6.5-.9 1.1-1 1.7l-.2 1.5h-4.8l-.2-1.5c-.1-.6-.4-1.2-1-1.7A6 6 0 0 1 12 3Z",
  settings:
    "M12 8.5A3.5 3.5 0 1 0 12 15.5 3.5 3.5 0 0 0 12 8.5Zm8-1.1-1.6-.5a6.6 6.6 0 0 0-.6-1.4l.8-1.5-1.6-1.6-1.5.8a6.6 6.6 0 0 0-1.4-.6L13.5 1h-3l-.6 1.6a6.6 6.6 0 0 0-1.4.6l-1.5-.8L5.4 4l.8 1.5a6.6 6.6 0 0 0-.6 1.4L4 7.5v3l1.6.5c.15.5.35 1 .6 1.4L5.4 14l1.6 1.6 1.5-.8c.44.26.91.46 1.4.6l.6 1.6h3l.6-1.6c.5-.14.97-.34 1.4-.6l1.5.8L18.6 14l-.8-1.5c.25-.44.45-.91.6-1.4l1.6-.6v-3Z",
  lab: "M9 3h6M10 3v6.2L4.6 18.4A2 2 0 0 0 6.3 21.5h11.4a2 2 0 0 0 1.7-3.1L14 9.2V3M7.5 15h9",
  alert: "M12 4 2.5 20h19L12 4Zm0 6v4.5m0 2.5v.01",
  user: "M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8Zm-7 8a7 7 0 0 1 14 0",
  inbox: "M4 13h4l1.5 3h5L16 13h4M4 13l2-8h12l2 8v6H4v-6Z",
  close: "M6 6l12 12M18 6 6 18",
  plus: "M12 5v14M5 12h14",
  play: "M7 5.5v13l11-6.5-11-6.5Z",
  check: "M4.5 12.5 9.5 17.5 19.5 7",
  x: "M6 6l12 12M18 6 6 18",
  trash: "M5 7h14M9 7V5a1 1 0 0 1 1-1h4a1 1 0 0 1 1 1v2m-9 0 1 13h8l1-13",
  edit: "M4 20h4L20 8l-4-4L4 16v4Zm11-13 3 3",
  camera: "M4 8h3l1.5-2.5h7L17 8h3a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V9a1 1 0 0 1 1-1Zm8 2.5a3.5 3.5 0 1 0 0 7 3.5 3.5 0 0 0 0-7Z",
  code: "M8.5 7 3.5 12l5 5M15.5 7l5 5-5 5",
  send: "M4 12 20 4l-4 8 4 8-16-8Z",
  clock: "M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16Zm0 3v5l3.5 2",
  workspace:
    "M3 5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5Zm4 0v14M9 8h8M9 12h8M9 16h5",
  "panel-left-close":
    "M9 5H5a2 2 0 0 0-2 2v10a2 2 0 0 0 2 2h4M15 9l-3 3 3 3M9 12h11",
  "panel-left-open":
    "M9 5H5a2 2 0 0 0-2 2v10a2 2 0 0 0 2 2h4M13 9l3 3-3 3M9 12h11",
};

export function Icon({ name, className, size = 18 }: IconProps) {
  const d = PATHS[name] ?? PATHS.studio;
  const filled = name === "play";
  return (
    <svg
      className={className}
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill={filled ? "currentColor" : "none"}
      stroke={filled ? "none" : "currentColor"}
      strokeWidth={filled ? 0 : 1.5}
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <path d={d} />
    </svg>
  );
}
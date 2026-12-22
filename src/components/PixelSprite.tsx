import type { ReactElement } from "react";

// Pixel-art room emblems: 12x12 bitmaps drawn as SVG rects (crisp at any size, no image files).
// Legend: k = outline, c = room colour, w = highlight, s = shade of room colour, . = empty.

const SPRITES: Record<string, string[]> = {
  game: [
    "............",
    "............",
    "..kkkkkkkk..",
    ".kccccccccck",
    "kcckcccccwck",
    "kckkkccwcwck",
    "kcckcccccwck",
    "kccccccccck.",
    ".kcccckkcck.",
    "..kkkk..kkk.",
    "............",
    "............",
  ],
  video: [
    "............",
    ".kkkkkkkkkk.",
    "kwwkkwwkkwwk",
    "kkkkkkkkkkkk",
    "kccccccccck.",
    "kcccwcccccck",
    "kcccwwccccck",
    "kcccwwwcccck",
    "kcccwwccccck",
    "kcccwcccccck",
    "kkkkkkkkkkkk",
    "............",
  ],
  app: [
    "............",
    "kkkkkkkkkkkk",
    "kwwwwwwwwwwk",
    "kwkwkwwwwwwk",
    "kkkkkkkkkkkk",
    "kccccccccck.",
    "kcwwwcccccck",
    "kccccwwwcck.",
    "kcwwwcccccck",
    "kccccccccck.",
    "kkkkkkkkkkkk",
    "............",
  ],
  design: [
    "........kk..",
    ".......kwck.",
    "......kwcck.",
    ".....kwcck..",
    "....kwcck...",
    "...kwcck....",
    "..kwcck.....",
    ".kwcck......",
    "kcccck......",
    "kcckk.......",
    "kkk.........",
    "............",
  ],
  clients: [
    "............",
    "............",
    "...kkkkkk...",
    "...kccccck..",
    "kkkkkkkkkkkk",
    "kcccccccccck",
    "kccwwccwwcck",
    "kcccccccccck",
    "kcccccckkcck",
    "kcccccckkcck",
    "kkkkkkkkkkkk",
    "............",
  ],
  media: [
    "............",
    "........kk..",
    ".......kwck.",
    "..kkkkkwcck.",
    ".kcccckwcck.",
    ".kcwwckwcck.",
    ".kccccckwck.",
    "..kkkkk.kk..",
    "...kcck.....",
    "...kcck.....",
    "....kk......",
    "............",
  ],
  ai: [
    "....kkkk....",
    "....kwwk....",
    "....kwwk....",
    "...kwwwwk...",
    "..kwwccwwk..",
    ".kwccccccwk.",
    "kwccwcccwcck",
    "kcccccccccck",
    "kcccwwcccck.",
    ".kcccccccck.",
    "..kkkkkkkk..",
    "............",
  ],
  studio: [
    "............",
    ".....kk.....",
    "....kccck...",
    "...kcccccck.",
    "..kccccccck.",
    ".kkkkkkkkkk.",
    ".kwwckwwckk.",
    ".kwwckwwckk.",
    ".kcccckkcck.",
    ".kcccckkcck.",
    ".kkkkkkkkkk.",
    "............",
  ],
  settings: [
    "............",
    "....kkkk....",
    ".kk.kccck.kk",
    ".kckkccckkck",
    "..kccwwcck..",
    ".kccwkkwcck.",
    ".kccwkkwcck.",
    "..kccwwcck..",
    ".kckkccckkck",
    ".kk.kcckk.k.",
    "....kkkk....",
    "............",
  ],
};

interface Props {
  name: string;
  color?: string;
  size?: number;
  className?: string;
}

export function PixelSprite({ name, color = "#2350e8", size = 24, className }: Props) {
  const rows = SPRITES[name] ?? SPRITES.studio;
  const fill: Record<string, string> = {
    k: "var(--outline)",
    c: color,
    w: "#ffffff",
    s: color,
  };
  const rects: ReactElement[] = [];
  rows.forEach((row, y) => {
    [...row].forEach((ch, x) => {
      if (ch === "." || !fill[ch]) return;
      rects.push(<rect key={`${x}-${y}`} x={x} y={y} width="1.02" height="1.02" fill={fill[ch]} />);
    });
  });
  return (
    <svg className={className} width={size} height={size} viewBox="0 0 12 12" shapeRendering="crispEdges" aria-hidden="true" style={{ imageRendering: "pixelated" }}>
      {rects}
    </svg>
  );
}

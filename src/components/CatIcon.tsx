// Line icons of the catalog's sections, the same drawings as on the site.
const PATHS: Record<string, string> = {
  all: "M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h6v6h-6z",
  Animations: "M13 4.5a1.5 1.5 0 1 0 0 .01M8 21l3-6 3 2v4M11 15l1-6-4 2v3M12 9l3 3h3",
  "Gameplay Modifications": "M7 7h10a5 5 0 0 1 0 10c-2 0-2.5-2-5-2s-3 2-5 2A5 5 0 0 1 7 7zM8 10v4M6 12h4M16 11h.01M18 13h.01",
  HUD: "M3 5h18v14H3zM3 9h18M7 15h4M15 13h3v3h-3z",
  Maps: "M9 4 3 6v14l6-2 6 2 6-2V4l-6 2zM9 4v14M15 6v14",
  "Model Replacement": "M12 3l8 4.5v9L12 21l-8-4.5v-9zM4 7.5l8 4.5 8-4.5M12 12v9",
  "Other/Misc": "M5 12h.01M12 12h.01M19 12h.01M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18z",
  "Quality of Life/Fixes": "M14.5 6.5a4 4 0 0 1 5-4l-2.5 2.6.4 2.5 2.5.4L22.5 5.5a4 4 0 0 1-5.3 5L8 20a2.1 2.1 0 0 1-3-3l9.5-9.2z",
  Skins: "M9 4 4 7l2 4 2-1v10h8V10l2 1 2-4-5-3a3 3 0 0 1-6 0z",
  Sounds: "M4 9h4l5-4v14l-5-4H4zM16.5 9a4 4 0 0 1 0 6M19 6.5a8 8 0 0 1 0 11",
};

export default function CatIcon({ name }: { name: string }) {
  return (
    <svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d={PATHS[name] ?? PATHS["Other/Misc"]} />
    </svg>
  );
}

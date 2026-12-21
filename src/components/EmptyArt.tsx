import type { ReactNode } from "react";

export type Art = "stats" | "library" | "search" | "downloads" | "profiles" | "loadouts" | "skins" | "catalog" | "problem";

// Line drawings on a 96 grid: the body in the muted ink, one detail in the accent.
const A = { stroke: "var(--accent)" } as const;
const art: Record<Art, ReactNode> = {
  stats: (
    <>
      <path d="M16 78h64" />
      <rect x="20" y="52" width="12" height="26" rx="3" />
      <rect x="42" y="36" width="12" height="42" rx="3" />
      <rect x="64" y="22" width="12" height="56" rx="3" />
      <path d="M22 40 44 24l14 8 22-16" {...A} />
      <circle cx="80" cy="16" r="2.4" fill="var(--accent)" stroke="none" />
    </>
  ),
  library: (
    <>
      <path d="M12 30a5 5 0 0 1 5-5h18l7 7h37a5 5 0 0 1 5 5v33a5 5 0 0 1-5 5H17a5 5 0 0 1-5-5V30Z" />
      <path d="M30 52h36M30 62h22" {...A} />
    </>
  ),
  search: (
    <>
      <circle cx="42" cy="42" r="22" />
      <path d="m58.5 58.5 20 20" {...A} strokeWidth="4" />
      <path d="M33 42h18" />
    </>
  ),
  downloads: (
    <>
      <path d="M14 56v14a6 6 0 0 0 6 6h56a6 6 0 0 0 6-6V56" />
      <path d="M14 56h22l4 8h16l4-8h22" />
      <path d="M48 16v32m-11-10 11 11 11-11" {...A} />
    </>
  ),
  profiles: (
    <>
      <path d="m48 14 32 15-32 15-32-15 32-15Z" />
      <path d="m16 47 32 15 32-15" />
      <path d="m16 63 32 15 32-15" {...A} />
    </>
  ),
  loadouts: (
    <>
      <rect x="14" y="18" width="68" height="60" rx="8" />
      <path d="M26 36h26M26 48h44M26 60h32" />
      <circle cx="64" cy="36" r="5" {...A} />
      <circle cx="40" cy="60" r="5" {...A} />
    </>
  ),
  skins: (
    <>
      <path d="M30 40a18 18 0 1 1 36 0v6a18 18 0 0 1-36 0v-6Z" />
      <path d="M22 84c2-14 12-20 26-20s24 6 26 20" />
      <path d="M36 42h24" {...A} />
    </>
  ),
  catalog: (
    <>
      <rect x="14" y="14" width="28" height="28" rx="6" />
      <rect x="54" y="14" width="28" height="28" rx="6" />
      <rect x="14" y="54" width="28" height="28" rx="6" />
      <rect x="54" y="54" width="28" height="28" rx="6" {...A} />
    </>
  ),
  problem: (
    <>
      <path d="M48 14 84 78H12L48 14Z" />
      <path d="M48 38v20" {...A} strokeWidth="4" />
      <circle cx="48" cy="67" r="2.6" fill="var(--accent)" stroke="none" />
    </>
  ),
};

export default function EmptyArt({ name }: { name: Art }) {
  return (
    <svg className="blank-art" viewBox="0 0 96 96" width="96" height="96" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      {art[name]}
    </svg>
  );
}

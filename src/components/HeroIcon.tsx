import { heroColor, useHeroPortraits } from "../lib/portraits";

/** A round hero portrait on the hero's own colour. Nothing is drawn when the name is not a hero. */
export default function HeroIcon({ name, fallback, className = "", title }: { name: string; fallback?: string; className?: string; title?: string }) {
  const src = useHeroPortraits()(name) ?? fallback;
  if (!src) return null;
  return <img className={`hero-ico ${className}`} src={src} alt={title ?? ""} title={title} loading="lazy" style={{ backgroundColor: heroColor(name) }} />;
}

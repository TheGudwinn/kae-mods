// What goes to the squad with an invitation: the mods that are on, the crosshair and the config, so a newcomer
// can have the same in one go. Nothing is taken without the sender's tick, nothing is set without the receiver's.
import { call, type InstalledMod } from "../../lib/api";
import { toCode, type Crosshair } from "../../lib/crosshair";
import { stored } from "../../lib/stored";
import type { SharedMod } from "./chat";

export const withKit = stored<boolean>("kae.squadKit", false, (v): v is boolean => typeof v === "boolean");
export type Kit = { mods: SharedMod[]; crosshair: string; cfg: string };

export async function myKit(mods: InstalledMod[]): Promise<Kit> {
  const ids = mods.filter((m) => m.enabled).map((m) => m.id);
  // a part that cannot be read is simply left out
  const [shared, cross, cfg] = await Promise.all([
    call<SharedMod[]>("shared_mods", { ids }).catch(() => []),
    call<{ current: Crosshair | null }>("crosshair_state").then((s) => (s.current ? toCode(s.current) : ""), () => ""),
    call<string>("autoexec_read").then((s) => s.trim(), () => ""),
  ]);
  return { mods: shared, crosshair: cross, cfg };
}

/** «The game shows this»: common errors and symptoms, and what the launcher does about each. */

/** `gameinfo`: restore the lines that load the mods. `repair`: models and texts. `autoexec`: camera lines there.
 *  `off:*`: switch the mods of that finding off (the library's undo brings them back). */
export type Step = "gameinfo" | "repair" | "autoexec" | "off:broken_vpk" | "off:old_game_data" | "off:hud" | "off:camera_mod";

export type Problem = {
  id: string;
  /** The words of the game itself, shown as they are. */
  message?: string;
  steps: Step[];
  /** Runs only when the steps before it found nothing to do. */
  last?: Step;
};

export const PROBLEMS: Problem[] = [
  { id: "keys", message: "Unable to read default keybinding configuration", steps: ["gameinfo"] },
  { id: "noMods", steps: ["gameinfo", "repair"] },
  { id: "fatal", message: "FATAL ERROR", steps: ["gameinfo", "off:broken_vpk", "off:old_game_data", "off:hud"] },
  { id: "kv3", message: "Error Parsing in KV3 data", steps: ["off:broken_vpk", "off:old_game_data"] },
  { id: "child", message: "Unable to find child", steps: ["off:hud"] },
  { id: "black", steps: ["gameinfo", "off:broken_vpk", "off:hud", "off:old_game_data"] },
  { id: "heroes", steps: ["off:old_game_data"] },
  { id: "texts", steps: ["repair"] },
  { id: "red", steps: ["repair", "off:broken_vpk"] },
  { id: "camera", steps: ["autoexec", "repair"], last: "off:camera_mod" },
  { id: "steps", steps: ["repair"] },
];

/** The launcher is built in two editions: the full one and "deadlock" (`--mode deadlock`), which knows only one game. */
export const HAS_MINECRAFT = import.meta.env.MODE !== "deadlock";

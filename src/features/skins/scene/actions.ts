/** Something the hero can be shown doing: clips played one after another. */
export type PreviewAnimationChoice = {
  id: string;
  kind: "movement" | "ability";
  label: string;
  clips: string[];
  /** English name of the ability, when the clips are named after it. */
  ability?: string | null;
};

/** `name` is the English one: clips are named in English. */
export type HeroAbility = { className: string; name: string };

export type AbilitySlots = {
  slots: { ability: HeroAbility; action: PreviewAnimationChoice | null }[];
  /** Ability actions no slot was sure about. */
  rest: PreviewAnimationChoice[];
};

const SLOTS = 4;

const wordsOf = (s: string) =>
  s
    .replace(/['’]/g, "")
    .toLowerCase()
    .split(/[^\p{L}\p{N}]+/u)
    .filter(Boolean);

type Known = { words: Set<string>; full: string[] };

function known(ability: HeroAbility): Known {
  const names = [wordsOf(ability.className), wordsOf(ability.name)];
  return { words: new Set(names.flat()), full: names.map((n) => n.join("")).filter(Boolean) };
}

/** 2: a word or the whole name; 1: a part of the name, or one of its words with a short ending. */
function score(word: string, slot: number, { words, full }: Known): number {
  if (word === "ult") return slot === SLOTS - 1 ? 2 : 0;
  if (words.has(word) || full.includes(word)) return 2;
  if (word.length < 4) return 0;
  const longer = [...words].some((w) => w.length >= 4 && word.startsWith(w) && word.length - w.length <= 2);
  return longer || full.some((f) => f.includes(word)) ? 1 : 0;
}

/** The slot with more points than any other, or -1. */
function best(points: number[]): number {
  const most = Math.max(0, ...points);
  return most > 0 && points.indexOf(most) === points.lastIndexOf(most) ? points.indexOf(most) : -1;
}

/** Puts the ability actions on the hero's four abilities. Movements are not looked at. */
export function assignAbilitySlots(actions: PreviewAnimationChoice[], abilities: HeroAbility[]): AbilitySlots {
  const slots: AbilitySlots["slots"] = abilities.slice(0, SLOTS).map((ability) => ({ ability, action: null }));
  const about = slots.map((s) => known(s.ability));
  const own = actions.filter((a) => a.kind === "ability");

  /** How sure the match is (0 is the surest) and the slot. */
  const wish = (action: PreviewAnimationChoice): [number, number] => {
    const name = action.ability ? wordsOf(action.ability).join("") : "";
    const named = name ? slots.findIndex((s) => wordsOf(s.ability.name).join("") === name) : -1;
    if (named >= 0) return [0, named];
    const words = wordsOf(action.id.replace(/^ability:/, ""));
    const whole = about.map((a, i) => score(words.join(""), i, a));
    // two slots the whole name fits equally well: the single words would only guess
    if (whole.some((points) => points > 0)) return [1, best(whole)];
    const long = words.filter((w) => w.length >= 3);
    return [2, best(about.map((a, i) => long.reduce((sum, w) => sum + score(w, i, a), 0)))];
  };

  const wishes = own.map((action) => ({ action, wish: wish(action) }));
  const placed = new Set<PreviewAnimationChoice>();
  for (const step of [0, 1, 2]) {
    for (const { action, wish } of wishes) {
      const slot = wish[0] === step ? slots[wish[1]] : undefined;
      if (!slot || slot.action) continue;
      slot.action = action;
      placed.add(action);
    }
  }
  return { slots, rest: own.filter((a) => !placed.has(a)) };
}

// Who Pip is: the meerkat (design/pip/pip.svg, dressed by a skin from ./skins) or one of
// the anime characters (design/pip/pip-anime.svg, coloured by a theme below). Neither
// choice ever changes state colours, labels or meaning.
export const CHARACTERS = [
  { id: "meerkat", name: "Meerkat", blurb: "The original sentry, in six outfits." },
  { id: "pip-f", name: "Pip ♀", blurb: "Hooded watch coat with meerkat ears, long hair and a scarf." },
  { id: "pip-m", name: "Pip ♂", blurb: "The same hooded coat and scarf, with short hair." },
  { id: "vanguard-m", name: "Vanguard ♂", blurb: "Crested bronze helmet, breastplate, cloak and spear." },
  { id: "vanguard-f", name: "Vanguard ♀", blurb: "The same armour, with long hair and a braid." },
  { id: "action-m", name: "Action ♂", blurb: "Spiky hair, headband, shoulder guards and a split coat." },
  { id: "action-f", name: "Action ♀", blurb: "High ponytail, headband and a mandarin-collar battle dress." },
] as const;

export type Character = (typeof CHARACTERS)[number]["id"];
export type AnimeCharacter = Exclude<Character, "meerkat">;

export const DEFAULT_CHARACTER: Character = "meerkat";

export function isCharacter(value: unknown): value is Character {
  return CHARACTERS.some((c) => c.id === value);
}

export function isAnime(character: Character): character is AnimeCharacter {
  return character !== "meerkat";
}

// Colour themes for the anime characters. The meerkat keeps its own outfits (./skins).
export const THEMES = [
  { id: "nightwatch", name: "Night Watch", blurb: "Navy, vermilion, sandy hair and honey eyes." },
  { id: "frost", name: "Frost", blurb: "Pale steel, blue, silver hair and blue eyes." },
  { id: "ranger", name: "Ranger", blurb: "Teal, amber, dark hair and green eyes." },
] as const;

export type Theme = (typeof THEMES)[number]["id"];

export const DEFAULT_THEME: Theme = "nightwatch";

export function isTheme(value: unknown): value is Theme {
  return THEMES.some((t) => t.id === value);
}

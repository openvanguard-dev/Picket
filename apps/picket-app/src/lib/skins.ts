// Character themes for Pip (design/reference/character-themes). A theme changes only
// Pip's outfit and fur; state colours, labels and icons never depend on it.
import { writable, type Writable } from "svelte/store";

export const SKINS = [
  { id: "nightwatch", name: "Night Watch", blurb: "The original sentry, with a lantern when a session needs you." },
  { id: "scout", name: "Scout", blurb: "Ranger hat, neckerchief and satchel." },
  { id: "nightowl", name: "Night Owl", blurb: "Knit beanie and striped scarf for late sessions." },
  { id: "tinkerer", name: "Tinkerer", blurb: "Goggles up, tool belt on, wrench at the hip." },
  { id: "frost", name: "Frost", blurb: "Silver coat and slate mask." },
  { id: "vanguard", name: "Vanguard", blurb: "Crested helm, breastplate, red cloak, shield and spear." },
] as const;

export type Skin = (typeof SKINS)[number]["id"];

export const DEFAULT_SKIN: Skin = "nightwatch";
export const STORAGE_KEY = "picket.skin";

export function isSkin(value: unknown): value is Skin {
  return SKINS.some((s) => s.id === value);
}

/** The saved theme, or the default when storage is empty, unknown or unavailable. */
export function loadSkin(storage: Pick<Storage, "getItem"> | undefined = globalThis.localStorage): Skin {
  try {
    const saved = storage?.getItem(STORAGE_KEY);
    return isSkin(saved) ? saved : DEFAULT_SKIN;
  } catch {
    return DEFAULT_SKIN;
  }
}

/** Remembers the theme for this device. Losing it (private mode, blocked storage) is harmless. */
export function saveSkin(skin: Skin, storage: Pick<Storage, "setItem"> | undefined = globalThis.localStorage): void {
  try {
    storage?.setItem(STORAGE_KEY, skin);
  } catch {
    // Keep the choice for this session only.
  }
}

function createSkinStore(): Writable<Skin> {
  const store = writable<Skin>(loadSkin());
  return {
    ...store,
    set(value) {
      saveSkin(value);
      store.set(value);
    },
    update(fn) {
      store.update((current) => {
        const next = fn(current);
        saveSkin(next);
        return next;
      });
    },
  };
}

/** The current character theme, shared by every Pip in the app. */
export const skin = createSkinStore();

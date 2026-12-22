// Appearance settings shared by the popover and the companion window. Inside Tauri they
// live on the Rust side (it configures the windows); in a browser and in tests they live
// in localStorage.
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { derived, get, writable, type Writable } from "svelte/store";
import { DEFAULT_CHARACTER, DEFAULT_THEME, isCharacter, isTheme, type Character, type Theme } from "./characters";
import { DEFAULT_SKIN, STORAGE_KEY as LEGACY_SKIN_KEY, isSkin, type Skin } from "./skins";

export type Style = "classic" | "companion";
export type Animation = "lively" | "calm" | "still";
export type Talk = "quiet" | "chatty";
export type PipSize = "s" | "m" | "l";
export type Corner = "top-left" | "top-right" | "bottom-left" | "bottom-right";
/** What Pip shows about running subagents and token usage (read-only insight). */
export type UsageDisplay = "both" | "tokens" | "agents" | "off";

export interface Settings {
  style: Style;
  /** The meerkat or one of the anime characters. */
  character: Character;
  /** The meerkat's outfit. */
  skin: Skin;
  /** The anime characters' colours. */
  theme: Theme;
  animation: Animation;
  talk: Talk;
  size: PipSize;
  corner: Corner;
  /** Background opacity of the popover and speech bubbles, in percent (60–100). */
  opacity: number;
  /** Native blur behind the popover. */
  frosted: boolean;
  /** Keep Picket's windows out of screen sharing and screenshots. */
  hideFromCapture: boolean;
  sounds: boolean;
  /** Subagents and token usage on Pip and in the sessions list. */
  usage: UsageDisplay;
}

export const MIN_OPACITY = 60;
export const MAX_OPACITY = 100;

export const DEFAULT_SETTINGS: Settings = {
  style: "classic",
  character: DEFAULT_CHARACTER,
  skin: DEFAULT_SKIN,
  theme: DEFAULT_THEME,
  animation: "lively",
  talk: "quiet",
  size: "m",
  corner: "bottom-right",
  opacity: 85,
  frosted: true,
  hideFromCapture: true,
  sounds: false,
  usage: "both",
};

/** Pip's drawn size in points for each size setting (matches settings.rs). */
export const PIP_POINTS: Record<PipSize, number> = { s: 96, m: 128, l: 168 };

export type Unsubscribe = () => void;

export interface SettingsBackend {
  load(): Promise<Settings>;
  save(settings: Settings): Promise<Settings>;
  onChange(cb: (settings: Settings) => void): Unsubscribe;
}

export class TauriSettingsBackend implements SettingsBackend {
  load(): Promise<Settings> {
    return invoke<Settings>("get_settings");
  }
  save(settings: Settings): Promise<Settings> {
    return invoke<Settings>("set_settings", { settings });
  }
  onChange(cb: (settings: Settings) => void): Unsubscribe {
    let stop: (() => void) | undefined;
    let cancelled = false;
    listen<Settings>("picket://settings", (e) => cb(e.payload)).then((un) => {
      if (cancelled) un();
      else stop = un;
    });
    return () => {
      cancelled = true;
      stop?.();
    };
  }
}

export const LOCAL_KEY = "picket.settings";

/** Browser and test backend; storage problems only lose persistence. */
export class LocalSettingsBackend implements SettingsBackend {
  constructor(private storage: Storage | undefined = globalThis.localStorage) {}
  async load(): Promise<Settings> {
    try {
      const raw = this.storage?.getItem(LOCAL_KEY);
      return normalize(raw ? JSON.parse(raw) : {});
    } catch {
      return { ...DEFAULT_SETTINGS };
    }
  }
  async save(settings: Settings): Promise<Settings> {
    const next = normalize(settings);
    try {
      this.storage?.setItem(LOCAL_KEY, JSON.stringify(next));
    } catch {
      // Keep the change for this session only.
    }
    return next;
  }
  onChange(): Unsubscribe {
    return () => {};
  }
}

export function createSettingsBackend(): SettingsBackend {
  return isTauri() ? new TauriSettingsBackend() : new LocalSettingsBackend();
}

const pick = <T extends string>(value: unknown, allowed: readonly T[], fallback: T): T =>
  allowed.includes(value as T) ? (value as T) : fallback;

/** Fills gaps and fixes out-of-range values, field by field (matches settings.rs). */
export function normalize(input: Partial<Record<keyof Settings, unknown>>): Settings {
  const d = DEFAULT_SETTINGS;
  const opacity = Number(input.opacity);
  return {
    style: pick(input.style, ["classic", "companion"], d.style),
    character: isCharacter(input.character) ? input.character : d.character,
    skin: isSkin(input.skin) ? input.skin : d.skin,
    theme: isTheme(input.theme) ? input.theme : d.theme,
    animation: pick(input.animation, ["lively", "calm", "still"], d.animation),
    talk: pick(input.talk, ["quiet", "chatty"], d.talk),
    size: pick(input.size, ["s", "m", "l"], d.size),
    corner: pick(input.corner, ["top-left", "top-right", "bottom-left", "bottom-right"], d.corner),
    opacity: Number.isFinite(opacity) ? Math.min(MAX_OPACITY, Math.max(MIN_OPACITY, Math.round(opacity))) : d.opacity,
    frosted: typeof input.frosted === "boolean" ? input.frosted : d.frosted,
    hideFromCapture: typeof input.hideFromCapture === "boolean" ? input.hideFromCapture : d.hideFromCapture,
    sounds: typeof input.sounds === "boolean" ? input.sounds : d.sounds,
    usage: pick(input.usage, ["both", "tokens", "agents", "off"], d.usage),
  };
}

/** The current settings; every window keeps its copy in sync through the backend. */
export const settings = writable<Settings>({ ...DEFAULT_SETTINGS });

let backend: SettingsBackend = new LocalSettingsBackend();
let stopListening: Unsubscribe | undefined;

/** Loads settings and follows changes made in other windows. */
export async function initSettings(
  next: SettingsBackend = createSettingsBackend(),
  legacy: Storage | undefined = globalThis.localStorage,
): Promise<Settings> {
  backend = next;
  stopListening?.();
  stopListening = backend.onChange((s) => settings.set(normalize(s)));
  let loaded = normalize(await backend.load());
  // One-time move of the theme picked before settings existed.
  try {
    const old = legacy?.getItem(LEGACY_SKIN_KEY);
    if (isSkin(old)) {
      if (loaded.skin === DEFAULT_SETTINGS.skin && old !== loaded.skin) {
        loaded = await backend.save({ ...loaded, skin: old });
      }
      legacy?.removeItem(LEGACY_SKIN_KEY);
    }
  } catch {
    // Storage unavailable: nothing to migrate.
  }
  settings.set(loaded);
  return loaded;
}

/** Changes some settings, saves them and returns what was stored. */
export async function updateSettings(patch: Partial<Settings>): Promise<Settings> {
  const next = normalize({ ...get(settings), ...patch });
  settings.set(next);
  try {
    const saved = normalize(await backend.save(next));
    settings.set(saved);
    return saved;
  } catch {
    return next;
  }
}

/** The current character theme, shared by every Pip. Setting it saves the settings. */
export const skin: Writable<Skin> = {
  subscribe: derived(settings, (s) => s.skin).subscribe,
  set: (value) => void updateSettings({ skin: value }),
  update: (fn) => void updateSettings({ skin: fn(get(settings).skin) }),
};

/** Who Pip is everywhere: the meerkat or an anime character. Setting it saves the settings. */
export const character: Writable<Character> = {
  subscribe: derived(settings, (s) => s.character).subscribe,
  set: (value) => void updateSettings({ character: value }),
  update: (fn) => void updateSettings({ character: fn(get(settings).character) }),
};

/** The anime characters' colour theme. Setting it saves the settings. */
export const theme: Writable<Theme> = {
  subscribe: derived(settings, (s) => s.theme).subscribe,
  set: (value) => void updateSettings({ theme: value }),
  update: (fn) => void updateSettings({ theme: fn(get(settings).theme) }),
};

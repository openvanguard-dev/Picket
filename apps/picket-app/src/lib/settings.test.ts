import { get } from "svelte/store";
import { afterEach, describe, expect, it } from "vitest";
import {
  DEFAULT_SETTINGS,
  LOCAL_KEY,
  LocalSettingsBackend,
  initSettings,
  normalize,
  character,
  settings,
  skin,
  theme,
  updateSettings,
  type Settings,
  type SettingsBackend,
} from "./settings";

class MemoryBackend implements SettingsBackend {
  saved: Settings[] = [];
  constructor(private stored: Partial<Settings> = {}) {}
  async load() {
    return normalize(this.stored);
  }
  async save(s: Settings) {
    this.saved.push(s);
    this.stored = s;
    return s;
  }
  onChange() {
    return () => {};
  }
}

afterEach(async () => {
  await initSettings(new LocalSettingsBackend());
  await updateSettings({ ...DEFAULT_SETTINGS });
  localStorage.clear();
});

describe("settings", () => {
  it("fills gaps and fixes bad values field by field", () => {
    const s = normalize({ style: "companion", corner: "middle" as never, opacity: 10, skin: "pirate" as never, sounds: "yes" as never });
    expect(s).toEqual({ ...DEFAULT_SETTINGS, style: "companion", opacity: 60 });
    expect(normalize({ opacity: 250 }).opacity).toBe(100);
  });

  it("shows usage on Pip by default and accepts only known choices", () => {
    expect(DEFAULT_SETTINGS.usage).toBe("both");
    expect(normalize({ usage: "agents" }).usage).toBe("agents");
    expect(normalize({ usage: "cost" as never }).usage).toBe("both");
  });

  it("defaults to the meerkat in Night Watch and rejects unknown characters and themes", () => {
    expect([DEFAULT_SETTINGS.character, DEFAULT_SETTINGS.theme]).toEqual(["meerkat", "nightwatch"]);
    const s = normalize({ character: "robot" as never, theme: "neon" as never, skin: "scout" });
    expect([s.character, s.theme, s.skin]).toEqual(["meerkat", "nightwatch", "scout"]);
    expect(normalize({ character: "vanguard-f", theme: "ranger" })).toMatchObject({ character: "vanguard-f", theme: "ranger" });
  });

  it("saves the character and theme through their stores", async () => {
    const backend = new MemoryBackend({ skin: "tinkerer" });
    await initSettings(backend, undefined);
    character.set("pip-m");
    theme.set("frost");
    await Promise.resolve();
    expect(backend.saved.at(-1)).toMatchObject({ character: "pip-m", theme: "frost", skin: "tinkerer" });
  });

  it("migrates the theme picked before settings existed, once", async () => {
    localStorage.setItem("picket.skin", "scout");
    const backend = new MemoryBackend();
    const loaded = await initSettings(backend, localStorage);
    expect(loaded.skin).toBe("scout");
    expect(backend.saved).toHaveLength(1);
    expect(localStorage.getItem("picket.skin")).toBeNull();
  });

  it("does not overwrite a theme already chosen in settings", async () => {
    localStorage.setItem("picket.skin", "scout");
    const backend = new MemoryBackend({ skin: "vanguard" });
    expect((await initSettings(backend, localStorage)).skin).toBe("vanguard");
    expect(backend.saved).toHaveLength(0);
  });

  it("saves changes through the backend and the skin store", async () => {
    const backend = new MemoryBackend();
    await initSettings(backend, undefined);
    await updateSettings({ style: "companion" });
    skin.set("frost");
    await Promise.resolve();
    expect(get(settings).style).toBe("companion");
    expect(get(settings).skin).toBe("frost");
    expect(backend.saved.at(-1)?.skin).toBe("frost");
  });

  it("the local backend survives broken storage", async () => {
    localStorage.setItem(LOCAL_KEY, "{not json");
    expect(await new LocalSettingsBackend().load()).toEqual(DEFAULT_SETTINGS);
    expect(await new LocalSettingsBackend(undefined).save({ ...DEFAULT_SETTINGS, opacity: 70 })).toMatchObject({ opacity: 70 });
  });
});

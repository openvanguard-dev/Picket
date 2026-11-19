import { describe, expect, it } from "vitest";
import pipSvg from "../../../../design/pip/pip.svg?raw";
import { DEFAULT_SKIN, SKINS, STORAGE_KEY, isSkin, loadSkin, saveSkin } from "./skins";

describe("skins", () => {
  it("defaults to Night Watch when nothing valid is saved", () => {
    expect(loadSkin({ getItem: () => null })).toBe(DEFAULT_SKIN);
    expect(loadSkin({ getItem: () => "pirate" })).toBe(DEFAULT_SKIN);
    expect(loadSkin(undefined)).toBe(DEFAULT_SKIN);
  });

  it("survives storage that throws", () => {
    const broken = {
      getItem: () => {
        throw new Error("blocked");
      },
      setItem: () => {
        throw new Error("blocked");
      },
    };
    expect(loadSkin(broken)).toBe(DEFAULT_SKIN);
    expect(() => saveSkin("scout", broken)).not.toThrow();
  });

  it("round-trips a saved theme", () => {
    const data = new Map<string, string>();
    const storage = { getItem: (k: string) => data.get(k) ?? null, setItem: (k: string, v: string) => void data.set(k, v) };
    saveSkin("vanguard", storage);
    expect(data.get(STORAGE_KEY)).toBe("vanguard");
    expect(loadSkin(storage)).toBe("vanguard");
  });

  it("knows exactly the six themes", () => {
    expect(SKINS.map((s) => s.id)).toEqual(["nightwatch", "scout", "nightowl", "tinkerer", "frost", "vanguard"]);
    expect(isSkin("frost")).toBe(true);
    expect(isSkin("Frost")).toBe(false);
  });
});

describe("design/pip/pip.svg supports every theme", () => {
  it("defaults to Night Watch", () => {
    expect(pipSvg).toMatch(/<svg[^>]*data-skin="nightwatch"/);
  });

  it.each(["scout", "nightowl", "tinkerer", "vanguard"])("%s has costume layers and a CSS switch", (id) => {
    expect(pipSvg).toMatch(new RegExp(`data-skin-show="[^"]*\\b${id}\\b`));
    expect(pipSvg).toContain(`svg.pip[data-skin="${id}"] [data-skin-show~="${id}"]`);
  });

  it("frost is palette-only", () => {
    expect(pipSvg).not.toMatch(/data-skin-show="[^"]*\bfrost\b/);
    expect(pipSvg).toMatch(/svg\.pip\[data-skin="frost"\] \{[^}]*--pip-fur:/);
  });
});

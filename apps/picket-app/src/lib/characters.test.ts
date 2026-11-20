import { describe, expect, it } from "vitest";
import animeSvg from "../../../../design/pip/pip-anime.svg?raw";
import { CHARACTERS, DEFAULT_CHARACTER, DEFAULT_THEME, THEMES, isAnime, isCharacter, isTheme } from "./characters";

const MOODS = [
  "idle",
  "working",
  "needs-permission",
  "asking",
  "plan-review",
  "done",
  "denied",
  "timeout",
  "error",
  "offline",
  "no-sessions",
];

describe("characters and themes", () => {
  it("lists the meerkat first, then the six anime characters", () => {
    expect(CHARACTERS.map((c) => c.id)).toEqual(["meerkat", "pip-f", "pip-m", "vanguard-m", "vanguard-f", "action-m", "action-f"]);
    expect(DEFAULT_CHARACTER).toBe("meerkat");
    expect(isAnime("meerkat")).toBe(false);
    expect(isAnime("pip-m")).toBe(true);
    expect(isCharacter("robot")).toBe(false);
  });

  it("knows exactly three themes", () => {
    expect(THEMES.map((t) => t.id)).toEqual(["nightwatch", "frost", "ranger"]);
    expect(DEFAULT_THEME).toBe("nightwatch");
    expect(isTheme("scout")).toBe(false);
  });
});

describe("design/pip/pip-anime.svg", () => {
  it("defaults to Pip ♀ in Night Watch", () => {
    expect(animeSvg).toMatch(/<svg[^>]*class="pipa"[^>]*data-character="pip-f"[^>]*data-theme="nightwatch"/);
  });

  it.each(MOODS)("has a layer and a CSS switch for %s", (mood) => {
    expect(animeSvg).toMatch(new RegExp(`data-show="[^"]*(?<![\\w-])${mood}(?![\\w-])`));
    expect(animeSvg).toContain(`svg.pipa[data-mood="${mood}"] [data-show~="${mood}"]`);
  });

  it.each(["frost", "ranger"])("%s sets the colour roles", (id) => {
    const block = animeSvg.match(new RegExp(`svg\\.pipa\\[data-theme="${id}"\\] \\{([^}]*)\\}`))?.[1] ?? "";
    for (const role of ["--a-coat:", "--a-accent:", "--a-hair:", "--a-iris:"]) expect(block).toContain(role);
  });

  it("hides every character's layers from the others", () => {
    for (const id of ["pip-m", "vanguard-f", "action-m", "action-f"]) {
      expect(animeSvg).toContain(`class="only-${id}`);
      expect(animeSvg).toContain(`:not([data-character="${id}"]) .only-${id}`);
    }
    expect(animeSvg).toContain(`:not([data-character^="vanguard"]) .only-vanguard`);
    expect(animeSvg).toContain(`[data-character$="-m"] .female`);
    expect(animeSvg).toContain(`:not([data-character$="-m"]) .male`);
  });

  it("only animates under no-preference for reduced motion", () => {
    const style = animeSvg.slice(animeSvg.indexOf("<style>"), animeSvg.indexOf("</style>"));
    const outside = style.replace(/@media \(prefers-reduced-motion: no-preference\) \{[\s\S]*?\n\}/g, "");
    expect(outside).not.toMatch(/animation:\s*[a-z]/);
  });
});

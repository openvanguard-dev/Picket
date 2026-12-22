import { describe, expect, it } from "vitest";
import { badge, breakdown, compact, totals } from "./activity";
import { view } from "./fixtures";
import type { SessionView } from "./protocol";

const withActivity = (project: string, subagentsRunning: number, output?: number, agent = "claude"): SessionView => ({
  ...view(project, "working", agent),
  activity: {
    subagentsRunning,
    tokens: output === undefined ? undefined : { input: 8, output, cacheRead: 96_737, cacheWrite: 81_277, thinking: 289 },
  },
});

describe("usage insight", () => {
  it("formats compact numbers", () => {
    expect(compact(0)).toBe("0");
    expect(compact(577)).toBe("577");
    expect(compact(1_000)).toBe("1k");
    expect(compact(18_420)).toBe("18.4k");
    expect(compact(412_800)).toBe("413k");
    expect(compact(1_234_567)).toBe("1.2M");
  });

  it("sums sessions, keeping token kinds separate and skipping sessions without tokens", () => {
    const t = totals([withActivity("a", 2, 577), withActivity("b", 1, 100), withActivity("c", 1, undefined, "codex"), view("d", "idle")]);
    expect(t.subagents).toBe(4);
    expect(t.tokens).toEqual({ input: 16, output: 677, cacheRead: 193_474, cacheWrite: 162_554, thinking: 578 });
    expect(totals([withActivity("c", 1, undefined, "codex")]).tokens).toBeUndefined();
  });

  it("badge follows the setting and hides when there is nothing to show", () => {
    const t = totals([withActivity("a", 2, 18_420)]);
    expect(badge(t, "both")).toEqual({ text: "2 agents · 18.4k out", label: "2 subagents running, 18,420 output tokens" });
    expect(badge(t, "tokens")?.text).toBe("18.4k out");
    expect(badge(t, "agents")?.text).toBe("2 agents");
    expect(badge(t, "off")).toBeNull();
    expect(badge(totals([view("a", "idle")]), "both")).toBeNull();
    // No subagents running and no readable tokens: nothing to show.
    expect(badge(totals([withActivity("c", 0, undefined, "codex")]), "both")).toBeNull();
    expect(badge(totals([withActivity("c", 1, undefined, "codex")]), "tokens")).toBeNull();
  });

  it("breaks one session down by token kind", () => {
    expect(breakdown(withActivity("a", 1, 577), "both")).toEqual([
      "1 subagent",
      "in 8",
      "out 577 (thinking 289)",
      "cache read 96.7k",
      "cache write 81.3k",
    ]);
    expect(breakdown(withActivity("a", 1, 577), "agents")).toEqual(["1 subagent"]);
    expect(breakdown(withActivity("c", 0, undefined, "codex"), "both")).toEqual([]);
    expect(breakdown(view("d", "idle"), "both")).toEqual([]);
  });
});

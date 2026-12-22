// Read-only insight: running subagents and token usage, summed across sessions and
// shown on Pip. Token kinds stay separate; they are never added into one total.
import type { SessionView, TokenUsage } from "./protocol";
import type { UsageDisplay } from "./settings";

export interface Totals {
  /** Subagents running now, across all sessions. */
  subagents: number;
  /** Summed over the sessions that report tokens; undefined when none do. */
  tokens?: TokenUsage;
}

const ZERO: TokenUsage = { input: 0, output: 0, cacheRead: 0, cacheWrite: 0, thinking: 0 };

export function totals(sessions: SessionView[]): Totals {
  let subagents = 0;
  let tokens: TokenUsage | undefined;
  for (const s of sessions) {
    const a = s.activity;
    if (!a) continue;
    subagents += a.subagentsRunning;
    if (a.tokens) {
      const t: TokenUsage = tokens ?? { ...ZERO };
      t.input += a.tokens.input;
      t.output += a.tokens.output;
      t.cacheRead += a.tokens.cacheRead;
      t.cacheWrite += a.tokens.cacheWrite;
      t.thinking += a.tokens.thinking;
      tokens = t;
    }
  }
  return { subagents, tokens };
}

/** 577 → "577", 18_420 → "18.4k", 1_234_567 → "1.2M". */
export function compact(n: number): string {
  if (n < 1000) return String(n);
  const [value, unit] = n < 1e6 ? [n / 1e3, "k"] : n < 1e9 ? [n / 1e6, "M"] : [n / 1e9, "B"];
  const digits = value < 100 ? 1 : 0;
  return `${value.toFixed(digits).replace(/\.0$/, "")}${unit}`;
}

/** Full number with separators, for screen readers and tooltips. */
export function full(n: number): string {
  return n.toLocaleString("en-US");
}

const plural = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

/**
 * The short line on Pip's badge: output tokens and running subagents, filtered by the
 * setting. `null` hides the badge.
 */
export function badge(t: Totals, mode: UsageDisplay): { text: string; label: string } | null {
  if (mode === "off") return null;
  const text: string[] = [];
  const label: string[] = [];
  if (mode !== "tokens" && t.subagents > 0) {
    text.push(plural(t.subagents, "agent"));
    label.push(`${plural(t.subagents, "subagent")} running`);
  }
  if (mode !== "agents" && t.tokens) {
    text.push(`${compact(t.tokens.output)} out`);
    label.push(`${full(t.tokens.output)} output tokens`);
  }
  return text.length ? { text: text.join(" · "), label: label.join(", ") } : null;
}

/** One session's full breakdown, as labelled parts. Empty when there is nothing to show. */
export function breakdown(s: SessionView, mode: UsageDisplay): string[] {
  const a = s.activity;
  if (!a || mode === "off") return [];
  const parts: string[] = [];
  if (mode !== "tokens" && a.subagentsRunning > 0) parts.push(plural(a.subagentsRunning, "subagent"));
  const t = a.tokens;
  if (mode !== "agents" && t) {
    parts.push(`in ${compact(t.input)}`);
    parts.push(`out ${compact(t.output)}${t.thinking ? ` (thinking ${compact(t.thinking)})` : ""}`);
    parts.push(`cache read ${compact(t.cacheRead)}`);
    parts.push(`cache write ${compact(t.cacheWrite)}`);
  }
  return parts;
}

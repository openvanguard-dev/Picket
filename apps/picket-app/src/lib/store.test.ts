import { afterEach, describe, expect, it, vi } from "vitest";
import { get } from "svelte/store";
import { at, permission, plan, question, T0, view } from "./fixtures";
import type { Message } from "./protocol";
import {
  createStore,
  expireTransient,
  globalMood,
  initialState,
  reduce,
  setConnected,
  TRANSIENT_MS,
  type PicketState,
} from "./store";

const run = (msgs: Message[], now = T0, from: PicketState = initialState) =>
  msgs.reduce((s, m) => reduce(s, m, now), from);

const snap = (sessions = [view("a", "idle")], pending = [] as ReturnType<typeof permission>[]): Message => ({
  type: "snapshot",
  sessions,
  pending,
});

describe("global mood", () => {
  it("is offline before any snapshot", () => {
    expect(globalMood(initialState, T0)).toBe("offline");
  });

  it("is no-sessions with a snapshot but no live sessions", () => {
    expect(globalMood(run([snap([])]), T0)).toBe("no-sessions");
    expect(globalMood(run([snap([view("a", "ended")])]), T0)).toBe("no-sessions");
  });

  it("follows needs-permission > asking > plan-review > working > done > idle", () => {
    const order = ["needs-permission", "asking", "plan-review", "working", "done", "idle"] as const;
    for (let i = 0; i < order.length; i++) {
      const sessions = order.slice(i).map((st, j) => view(`p${j}`, st));
      expect(globalMood(run([snap(sessions.reverse())]), T0)).toBe(order[i]);
    }
  });

  it("counts pending requests even before their session updates", () => {
    const s = run([snap([view("a", "working")], [plan("r1", "a", at(1))])]);
    expect(globalMood(s, T0)).toBe("plan-review");
    const s2 = reduce(s, { type: "request-added", request: question("r2", "a", at(2)) }, T0);
    expect(globalMood(s2, T0)).toBe("asking");
  });

  it("goes offline when the daemon goes away, and drops what it knew", () => {
    const s = setConnected(run([snap([view("a", "working")], [permission("r1", "a", at(0))])]), false);
    expect(globalMood(s, T0)).toBe("offline");
    expect(s.pending).toEqual([]);
    expect(s.sessions).toEqual([]);
  });
});

describe("pending queue", () => {
  it("orders oldest first on snapshot and on request-added", () => {
    const s = run([
      snap([view("a", "needs-permission")], [permission("late", "a", at(30)), permission("early", "a", at(10))]),
      { type: "request-added", request: question("middle", "a", at(20)) },
      { type: "request-added", request: permission("newest", "a", at(40)) },
    ]);
    expect(s.pending.map((r) => r.id)).toEqual(["early", "middle", "late", "newest"]);
  });

  it("does not duplicate a request added twice", () => {
    const r = permission("r1", "a", at(0));
    const s = run([snap(), { type: "request-added", request: r }, { type: "request-added", request: r }]);
    expect(s.pending).toHaveLength(1);
  });

  it("removes the card when the request is resolved", () => {
    const s = run([
      snap([view("a", "needs-permission")], [permission("r1", "a", at(0)), permission("r2", "a", at(1))]),
      { type: "request-resolved", requestId: "r1", resolution: "allowed" },
    ]);
    expect(s.pending.map((r) => r.id)).toEqual(["r2"]);
    expect(s.transient).toBeNull();
  });

  it("ignores resolutions of unknown requests", () => {
    const s0 = run([snap([view("a", "idle")], [permission("r1", "a", at(0))])]);
    const s1 = reduce(s0, { type: "request-resolved", requestId: "nope", resolution: "cancelled" }, T0);
    expect(s1.pending).toHaveLength(1);
  });
});

describe("sessions", () => {
  it("adds, updates in place and removes ended sessions", () => {
    let s = run([snap([view("a", "idle"), view("b", "working")])]);
    s = reduce(s, { type: "session-updated", session: view("a", "done") }, T0);
    expect(s.sessions.map((x) => [x.project, x.state])).toEqual([
      ["a", "done"],
      ["b", "working"],
    ]);
    s = reduce(s, { type: "session-updated", session: view("c", "working", "codex") }, T0);
    expect(s.sessions).toHaveLength(3);
    s = reduce(s, { type: "session-updated", session: view("b", "ended") }, T0);
    expect(s.sessions.map((x) => x.project)).toEqual(["a", "c"]);
  });

  it("keeps recent events", () => {
    const s = run([
      snap(),
      {
        type: "event-added",
        event: { id: "e1", ts: at(0), session: view("a", "idle"), kind: "turn-done" },
      },
    ]);
    expect(s.events.map((e) => e.id)).toEqual(["e1"]);
  });
});

describe("transient moods", () => {
  const base = () => run([snap([view("a", "needs-permission")], [permission("r1", "a", at(0)), permission("r2", "a", at(1))])]);

  it("shows denied for a while after a deny, then falls back", () => {
    const s = reduce(base(), { type: "request-resolved", requestId: "r1", resolution: "denied" }, T0);
    expect(globalMood(s, T0)).toBe("denied");
    expect(globalMood(s, T0 + TRANSIENT_MS - 1)).toBe("denied");
    expect(globalMood(s, T0 + TRANSIENT_MS)).toBe("needs-permission");
    expect(expireTransient(s, T0 + TRANSIENT_MS).transient).toBeNull();
  });

  it("shows timeout after a cancel with reason timeout, but not after other cancels", () => {
    const t = reduce(base(), { type: "request-resolved", requestId: "r1", resolution: "cancelled", reason: "timeout" }, T0);
    expect(globalMood(t, T0)).toBe("timeout");
    const e = reduce(
      base(),
      { type: "request-resolved", requestId: "r1", resolution: "cancelled", reason: "resolved-elsewhere" },
      T0,
    );
    expect(globalMood(e, T0)).toBe("needs-permission");
  });

  it("shows error after an error message", () => {
    const s = reduce(base(), { type: "error", code: "internal", message: "boom" }, T0);
    expect(globalMood(s, T0)).toBe("error");
    expect(globalMood(s, T0 + TRANSIENT_MS)).toBe("needs-permission");
  });

  // Decision: the transient mood sits on top of attention moods (the user sees the
  // result of what they just did); only offline beats it.
  it("overrides attention moods but not offline", () => {
    const s = reduce(base(), { type: "request-resolved", requestId: "r1", resolution: "denied" }, T0);
    expect(s.pending).toHaveLength(1);
    expect(globalMood(s, T0)).toBe("denied");
    expect(globalMood({ ...s, connected: false }, T0)).toBe("offline");
  });

  it("the store clears the transient mood on a timer", () => {
    vi.useFakeTimers();
    vi.setSystemTime(T0);
    const store = createStore();
    store.dispatch(snap([view("a", "needs-permission")], [permission("r1", "a", at(0))]));
    store.dispatch({ type: "request-resolved", requestId: "r1", resolution: "denied" });
    expect(get(store.mood)).toBe("denied");
    vi.advanceTimersByTime(TRANSIENT_MS + 1);
    expect(get(store).transient).toBeNull();
    expect(get(store.mood)).toBe("needs-permission");
    store.destroy();
  });

  afterEach(() => {
    vi.useRealTimers();
  });
});

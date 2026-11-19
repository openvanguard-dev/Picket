// UI state: a pure reducer over protocol messages, plus a small Svelte store around it.
import { derived, writable, type Readable } from "svelte/store";
import type { Event, Message, Mood, Request, RequestKind, SessionState, SessionView } from "./protocol";

/** How long a transient mood (denied / timeout / error) stays up, in ms. */
export const TRANSIENT_MS = 4000;
/** How many recent events to keep for display and notifications. */
export const MAX_EVENTS = 50;

export type TransientMood = "denied" | "timeout" | "error";

export interface Transient {
  mood: TransientMood;
  /** Epoch ms after which the transient mood no longer applies. */
  until: number;
  agent?: string;
  kind?: RequestKind;
}

export interface PicketState {
  /** False until the first snapshot, and whenever the daemon is unreachable. */
  connected: boolean;
  /** Live sessions (never `ended`). */
  sessions: SessionView[];
  /** Pending requests, oldest first. */
  pending: Request[];
  /** Recent events, oldest first. */
  events: Event[];
  transient: Transient | null;
}

export const initialState: PicketState = {
  connected: false,
  sessions: [],
  pending: [],
  events: [],
  transient: null,
};

/** Session-state priority for the global mood (spec/protocol.md §2). Higher wins. */
const PRIORITY: Record<Exclude<SessionState, "ended">, number> = {
  "needs-permission": 6,
  asking: 5,
  "plan-review": 4,
  working: 3,
  done: 2,
  idle: 1,
};

const KIND_STATE: Record<RequestKind, SessionState> = {
  permission: "needs-permission",
  question: "asking",
  plan: "plan-review",
};

function byTs(a: { ts: string }, b: { ts: string }): number {
  const ta = Date.parse(a.ts);
  const tb = Date.parse(b.ts);
  if (Number.isNaN(ta) || Number.isNaN(tb)) return a.ts < b.ts ? -1 : a.ts > b.ts ? 1 : 0;
  return ta - tb;
}

/** Stable oldest-first sort (equal timestamps keep arrival order). */
function sortPending(pending: Request[]): Request[] {
  return pending
    .map((r, i) => [r, i] as const)
    .sort(([a, ia], [b, ib]) => byTs(a, b) || ia - ib)
    .map(([r]) => r);
}

function sameSession(a: { agent: string; id: string }, b: { agent: string; id: string }): boolean {
  return a.agent === b.agent && a.id === b.id;
}

function transientFor(
  msg: Extract<Message, { type: "request-resolved" }>,
  req: Request | undefined,
  now: number,
): Transient | null {
  let mood: TransientMood | null = null;
  if (msg.resolution === "denied") mood = "denied";
  else if (msg.resolution === "cancelled" && msg.reason === "timeout") mood = "timeout";
  if (!mood) return null;
  return { mood, until: now + TRANSIENT_MS, agent: req?.session.agent, kind: req?.kind };
}

/** Apply one daemon → UI message. Pure: returns a new state. */
export function reduce(state: PicketState, msg: Message, now: number): PicketState {
  switch (msg.type) {
    case "snapshot":
      return {
        ...state,
        connected: true,
        sessions: msg.sessions.filter((s) => s.state !== "ended"),
        pending: sortPending(msg.pending),
      };
    case "session-updated": {
      const ended = msg.session.state === "ended";
      const idx = state.sessions.findIndex((s) => sameSession(s, msg.session));
      let sessions: SessionView[];
      if (idx < 0) sessions = ended ? state.sessions : [...state.sessions, msg.session];
      else if (ended) sessions = state.sessions.filter((_, i) => i !== idx);
      else sessions = state.sessions.map((s, i) => (i === idx ? msg.session : s)); // keep position
      return { ...state, sessions };
    }
    case "request-added": {
      const without = state.pending.filter((r) => r.id !== msg.request.id);
      return { ...state, pending: sortPending([...without, msg.request]) };
    }
    case "request-resolved": {
      const req = state.pending.find((r) => r.id === msg.requestId);
      const transient = transientFor(msg, req, now) ?? state.transient;
      return { ...state, pending: state.pending.filter((r) => r.id !== msg.requestId), transient };
    }
    case "event-added": {
      const events = [...state.events, msg.event].slice(-MAX_EVENTS);
      return { ...state, events };
    }
    case "error":
      return { ...state, transient: { mood: "error", until: now + TRANSIENT_MS } };
    default:
      // Messages addressed to hooks or ctl clients (decision, cancel, ack, …) do not change UI state.
      return state;
  }
}

/** Mark the daemon reachable or not. Going offline clears everything we knew. */
export function setConnected(state: PicketState, connected: boolean): PicketState {
  return connected ? { ...state, connected } : { ...initialState, transient: state.transient };
}

/** Raise a transient mood from the UI itself (e.g. a failed `respond`). */
export function raiseTransient(state: PicketState, mood: TransientMood, now: number): PicketState {
  return { ...state, transient: { mood, until: now + TRANSIENT_MS } };
}

/** Drop the transient mood once it has expired. */
export function expireTransient(state: PicketState, now: number): PicketState {
  return state.transient && state.transient.until <= now ? { ...state, transient: null } : state;
}

/**
 * The global mood (spec/protocol.md §2): offline, then a live transient mood
 * (denied / timeout / error, shown for TRANSIENT_MS after the resolution, on top of
 * everything else so the user sees the result of what just happened), then
 * no-sessions, then the highest-priority session state. Pending requests count
 * too, so a request that arrives before its session update still raises the mood.
 */
export function globalMood(state: PicketState, now: number): Mood {
  if (!state.connected) return "offline";
  if (state.transient && state.transient.until > now) return state.transient.mood;
  if (state.sessions.length === 0 && state.pending.length === 0) return "no-sessions";
  let best: Exclude<SessionState, "ended"> = "idle";
  const consider = (s: SessionState) => {
    if (s !== "ended" && PRIORITY[s] > PRIORITY[best]) best = s;
  };
  state.sessions.forEach((s) => consider(s.state));
  state.pending.forEach((r) => consider(KIND_STATE[r.kind]));
  return best;
}

export interface PicketStore extends Readable<PicketState> {
  mood: Readable<Mood>;
  dispatch(msg: Message): void;
  setConnected(connected: boolean): void;
  raise(mood: TransientMood): void;
  destroy(): void;
}

/** A Svelte store around `reduce`, with a timer that ends transient moods. */
export function createStore(clock: () => number = Date.now): PicketStore {
  const state = writable<PicketState>(initialState);
  let timer: ReturnType<typeof setTimeout> | undefined;

  const schedule = (s: PicketState) => {
    if (timer) clearTimeout(timer);
    timer = undefined;
    if (!s.transient) return;
    timer = setTimeout(
      () => state.update((cur) => expireTransient(cur, clock())),
      Math.max(0, s.transient.until - clock()),
    );
  };

  const apply = (fn: (s: PicketState) => PicketState) =>
    state.update((cur) => {
      const next = fn(cur);
      if (next.transient !== cur.transient) schedule(next);
      return next;
    });

  return {
    subscribe: state.subscribe,
    mood: derived(state, (s) => globalMood(s, clock())),
    dispatch: (msg) => apply((s) => reduce(s, msg, clock())),
    setConnected: (c) => apply((s) => setConnected(s, c)),
    raise: (mood) => apply((s) => raiseTransient(s, mood, clock())),
    destroy: () => {
      if (timer) clearTimeout(timer);
    },
  };
}

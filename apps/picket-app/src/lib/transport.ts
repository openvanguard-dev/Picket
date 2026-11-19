// How the UI talks to the daemon. Inside Tauri it goes through Rust commands and events
// (docs/contracts-phase1.md "UI app"); in a plain browser (pnpm dev) and in tests it
// uses a scripted mock.
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { demoSnapshot } from "./demo";
import type { Decision, Message, Resolution, SessionState, SessionView, Snapshot } from "./protocol";

export type Unsubscribe = () => void;

export interface Transport {
  snapshot(): Promise<Snapshot>;
  respond(requestId: string, decision: Decision): Promise<void>;
  onMessage(cb: (msg: Message) => void): Unsubscribe;
  /** Daemon reachability changes. Optional: the mock is always connected. */
  onConnection?(cb: (connected: boolean) => void): Unsubscribe;
}

/** Event name carrying one protocol `Message` from the Rust side. */
export const MESSAGE_EVENT = "picket://message";
/** Event name carrying `{ connected: boolean }` from the Rust side. */
export const CONNECTION_EVENT = "picket://connection";

function listenTo<T>(event: string, cb: (payload: T) => void): Unsubscribe {
  let stop: (() => void) | undefined;
  let cancelled = false;
  listen<T>(event, (e) => cb(e.payload)).then((un) => {
    if (cancelled) un();
    else stop = un;
  });
  return () => {
    cancelled = true;
    stop?.();
  };
}

export class TauriTransport implements Transport {
  snapshot(): Promise<Snapshot> {
    return invoke<Snapshot>("snapshot");
  }

  respond(requestId: string, decision: Decision): Promise<void> {
    return invoke<void>("respond", { requestId, decision });
  }

  onMessage(cb: (msg: Message) => void): Unsubscribe {
    return listenTo<Message>(MESSAGE_EVENT, cb);
  }

  onConnection(cb: (connected: boolean) => void): Unsubscribe {
    return listenTo<{ connected: boolean }>(CONNECTION_EVENT, (p) => cb(p.connected));
  }

}

const RESOLUTION: Record<Decision["kind"], Resolution> = {
  allow: "allowed",
  deny: "denied",
  answer: "answered",
  defer: "deferred",
};

const AFTER: Record<Decision["kind"], SessionState> = {
  allow: "working",
  answer: "working",
  deny: "idle",
  defer: "idle",
};

export interface MockOptions {
  snapshot?: Snapshot;
  /** Delay before the mock emits the resolution of a `respond`, in ms. */
  delayMs?: number;
  /** Make every `respond` fail (to exercise error handling). */
  failRespond?: boolean;
  /** Play a short scripted story (a session finishing) for `pnpm dev`. */
  demo?: boolean;
}

/** In-memory daemon stand-in with scripted demo data. */
export class MockTransport implements Transport {
  readonly responses: { requestId: string; decision: Decision }[] = [];
  private state: Snapshot;
  private listeners = new Set<(msg: Message) => void>();
  private timers: ReturnType<typeof setTimeout>[] = [];

  constructor(private opts: MockOptions = {}) {
    this.state = structuredClone(opts.snapshot ?? demoSnapshot());
    if (opts.demo) this.playDemo();
  }

  async snapshot(): Promise<Snapshot> {
    return structuredClone(this.state);
  }

  async respond(requestId: string, decision: Decision): Promise<void> {
    if (this.opts.failRespond) throw new Error("mock: respond failed");
    const req = this.state.pending.find((r) => r.id === requestId);
    if (!req) throw new Error(`unknown request ${requestId}`);
    this.responses.push({ requestId, decision: structuredClone(decision) });
    const resolve = () => {
      this.state.pending = this.state.pending.filter((r) => r.id !== requestId);
      this.emit({ type: "request-resolved", requestId, resolution: RESOLUTION[decision.kind] });
      const s = this.state.sessions.find((x) => x.agent === req.session.agent && x.id === req.session.id);
      if (s) this.updateSession(s, AFTER[decision.kind]);
    };
    if (this.opts.delayMs) this.timers.push(setTimeout(resolve, this.opts.delayMs));
    else resolve();
  }

  onMessage(cb: (msg: Message) => void): Unsubscribe {
    this.listeners.add(cb);
    return () => this.listeners.delete(cb);
  }

  /** Push a message to every listener (tests and the demo script use this). */
  emit(msg: Message): void {
    for (const cb of this.listeners) cb(msg);
  }

  dispose(): void {
    this.timers.forEach(clearTimeout);
    this.timers = [];
    this.listeners.clear();
  }

  private updateSession(s: SessionView, state: SessionState) {
    s.state = state;
    s.lastEventAt = new Date().toISOString();
    this.emit({ type: "session-updated", session: structuredClone(s) });
  }

  private playDemo() {
    // infra (Codex) finishes its turn after a while.
    this.timers.push(
      setTimeout(() => {
        const s = this.state.sessions.find((x) => x.project === "infra");
        if (!s) return;
        this.updateSession(s, "done");
        const { state: _state, lastEventAt: _at, ...session } = s;
        this.emit({
          type: "event-added",
          event: {
            id: "evt-infra-done",
            ts: new Date().toISOString(),
            session,
            kind: "turn-done",
            data: { message: "Terraform plan is clean. No changes." },
          },
        });
      }, 20_000),
    );
  }
}

/** Tauri transport inside the app; the scripted mock in a plain browser. */
export function createTransport(): Transport {
  return isTauri() ? new TauriTransport() : new MockTransport({ demo: true });
}

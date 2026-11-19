// Small builders for tests.
import type { Request, Session, SessionState, SessionView } from "./protocol";

export const T0 = Date.parse("2026-11-19T10:00:00.000Z");
export const at = (s: number) => new Date(T0 + s * 1000).toISOString();

export function session(project: string, agent = "claude"): Session {
  return { agent, id: `${agent}-${project}`, cwd: `/code/${project}`, project };
}

export function view(project: string, state: SessionState, agent = "claude"): SessionView {
  return { ...session(project, agent), state, lastEventAt: at(0) };
}

export function permission(id: string, project: string, ts: string, command = "ls -la"): Request {
  return {
    id,
    ts,
    session: session(project),
    kind: "permission",
    timeoutMs: 600_000,
    permission: { tool: "Bash", input: { command }, summary: `Run: ${command}` },
  };
}

export function question(id: string, project: string, ts: string, multiSelect = false): Request {
  return {
    id,
    ts,
    session: session(project),
    kind: "question",
    timeoutMs: 120_000,
    question: {
      questions: [
        {
          question: "Which color?",
          header: "Color",
          multiSelect,
          options: [{ label: "red", description: "Warm" }, { label: "green" }, { label: "blue" }],
        },
      ],
    },
  };
}

export function plan(id: string, project: string, ts: string): Request {
  return {
    id,
    ts,
    session: session(project),
    kind: "plan",
    timeoutMs: 120_000,
    plan: { markdown: "# Plan\n1. Add a table\n2. Write tests" },
  };
}

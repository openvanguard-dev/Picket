// Scripted demo data, mirrored by the Rust MockDaemonClient (src-tauri/src/daemon.rs).
// 3 sessions across 2 agents: api-service (Claude, needs permission for a Bash command,
// two subagents running), web-app (Claude, asking a question) and infra (Codex, working;
// no token usage, as Codex does not report it).
import type { Request, SessionView, Snapshot } from "./protocol";

const iso = (now: number, agoMs: number) => new Date(now - agoMs).toISOString();

export function demoSnapshot(now: number = Date.now()): Snapshot {
  const api = {
    agent: "claude",
    id: "8f1c2a7e-api",
    cwd: "/Users/dev/code/api-service",
    project: "api-service",
    branch: "main",
    terminal: { app: "iTerm.app", tty: "/dev/ttys004", pid: 4242 },
  };
  const web = {
    agent: "claude",
    id: "3b9d0c41-web",
    cwd: "/Users/dev/code/web-app",
    project: "web-app",
    branch: "feat/session-store",
    terminal: { app: "vscode", tty: "/dev/ttys007", pid: 5150 },
  };
  const infra = {
    agent: "codex",
    id: "c0dex-infra-01",
    cwd: "/Users/dev/code/infra",
    project: "infra",
    branch: "main",
    terminal: { app: "Apple_Terminal", tty: "/dev/ttys002", pid: 6001 },
  };

  const sessions: SessionView[] = [
    {
      ...api,
      state: "needs-permission",
      lastEventAt: iso(now, 12_000),
      activity: {
        subagentsRunning: 2,
        tokens: { input: 1_240, output: 18_420, cacheRead: 412_800, cacheWrite: 96_350, thinking: 5_120 },
      },
    },
    {
      ...web,
      state: "asking",
      lastEventAt: iso(now, 40_000),
      activity: {
        subagentsRunning: 0,
        tokens: { input: 310, output: 6_880, cacheRead: 128_400, cacheWrite: 41_200, thinking: 1_900 },
      },
    },
    { ...infra, state: "working", lastEventAt: iso(now, 5_000) },
  ];

  const pending: Request[] = [
    {
      id: "req-question-web",
      ts: iso(now, 40_000),
      session: web,
      kind: "question",
      timeoutMs: 120_000,
      question: {
        questions: [
          {
            question: "Which database should I use for the session store?",
            header: "Database",
            multiSelect: false,
            options: [
              { label: "Postgres", description: "Already in docker-compose.yml" },
              { label: "SQLite", description: "A single file in ./data" },
              { label: "Redis", description: "Fast, but needs a new service" },
            ],
          },
        ],
      },
    },
    {
      id: "req-permission-api",
      ts: iso(now, 12_000),
      session: api,
      kind: "permission",
      timeoutMs: 600_000,
      permission: {
        tool: "Bash",
        summary: "Run: npm test -- --runInBand --coverage=false",
        input: {
          command: "npm test -- --runInBand --coverage=false",
          description: "Run the test suite serially",
        },
      },
    },
  ];

  return { sessions, pending };
}

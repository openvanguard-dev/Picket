// User-side copy (spec/ui-guidelines.md §1.2): plain words, name the agent and the project.
import type { Mood, Request, Session } from "./protocol";
import type { PicketState } from "./store";

const AGENT_NAMES: Record<string, string> = {
  claude: "Claude",
  codex: "Codex",
  gemini: "Gemini",
  cursor: "Cursor",
  copilot: "Copilot",
  opencode: "opencode",
};

/** Short agent name used in sentences ("Claude wants to…"). */
export function agentName(agent: string): string {
  return AGENT_NAMES[agent] ?? agent.charAt(0).toUpperCase() + agent.slice(1);
}

/** Product name used for grouping ("Claude Code"). */
export function agentProduct(agent: string): string {
  return agent === "claude" ? "Claude Code" : agentName(agent);
}

/** Project name: the daemon fills `project`; fall back to the cwd basename. */
export function projectName(session: Session): string {
  if (session.project) return session.project;
  const parts = session.cwd.split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] ?? session.cwd;
}

const TERMINAL_NAMES: Record<string, string> = {
  "iTerm.app": "iTerm2",
  Apple_Terminal: "Terminal",
  vscode: "VS Code",
  WarpTerminal: "Warp",
  ghostty: "Ghostty",
  WezTerm: "WezTerm",
  tmux: "tmux",
  "com.mitchellh.ghostty": "Ghostty",
  "com.googlecode.iterm2": "iTerm2",
  "com.apple.Terminal": "Terminal",
};

export function terminalName(session: Session): string | undefined {
  const app = session.terminal?.app;
  if (!app) return undefined;
  return TERMINAL_NAMES[app] ?? app.replace(/\.app$/, "");
}

const EDIT_TOOLS = new Set(["Write", "Edit", "MultiEdit", "NotebookEdit", "apply_patch"]);

/** Card title, e.g. "Claude wants to run a command in api-service". */
export function requestTitle(req: Request): string {
  const who = agentName(req.session.agent);
  const where = projectName(req.session);
  switch (req.kind) {
    case "question":
      return `${who} has a question about ${where}`;
    case "plan":
      return `${who} has a plan for ${where}`;
    case "permission": {
      const tool = req.permission?.tool ?? "";
      if (tool === "Bash" || tool === "shell" || tool === "exec_command")
        return `${who} wants to run a command in ${where}`;
      if (EDIT_TOOLS.has(tool)) return `${who} wants to edit a file in ${where}`;
      if (tool === "Read") return `${who} wants to read a file in ${where}`;
      if (tool === "WebFetch" || tool === "WebSearch") return `${who} wants to use the web in ${where}`;
      return `${who} wants to use ${tool || "a tool"} in ${where}`;
    }
  }
}

/** "12s", "3m", "2h", "4d" since `ts`. */
export function shortAge(ts: string, now: number): string {
  const t = Date.parse(ts);
  if (Number.isNaN(t)) return "";
  const s = Math.max(0, Math.round((now - t) / 1000));
  if (s < 60) return `${s}s`;
  const m = Math.floor(s / 60);
  if (m < 60) return `${m}m`;
  const h = Math.floor(m / 60);
  if (h < 24) return `${h}h`;
  return `${Math.floor(h / 24)}d`;
}

/** "just now", "3m ago". */
export function ago(ts: string, now: number): string {
  const a = shortAge(ts, now);
  if (!a) return "";
  return a.endsWith("s") ? "just now" : `${a} ago`;
}

/** "2 minutes" for a request's timeout budget. */
export function budgetText(timeoutMs: number): string {
  const min = Math.round(timeoutMs / 60000);
  if (min >= 1) return `${min} minute${min === 1 ? "" : "s"}`;
  const s = Math.round(timeoutMs / 1000);
  return `${s} seconds`;
}

/** One-line explanation under the header label for the global mood. */
export function moodCopy(mood: Mood, state: PicketState): string {
  const firstPending = (kind: Request["kind"]) => state.pending.find((r) => r.kind === kind);
  const firstSession = (st: string) => state.sessions.find((s) => s.state === st);
  switch (mood) {
    case "needs-permission": {
      const r = firstPending("permission");
      return r ? `${requestTitle(r)}.` : "A session needs your OK.";
    }
    case "asking": {
      const r = firstPending("question");
      return r ? `${requestTitle(r)}.` : "A session has a question.";
    }
    case "plan-review": {
      const r = firstPending("plan");
      return r ? `${requestTitle(r)}. Take a look before it starts.` : "A plan is ready for review.";
    }
    case "working": {
      const s = firstSession("working");
      return s ? `${agentName(s.agent)} is working in ${projectName(s)}.` : "Your agents are working.";
    }
    case "done": {
      const s = firstSession("done");
      return s ? `${agentName(s.agent)} finished in ${projectName(s)}.` : "Your agents are done.";
    }
    case "idle":
      return "Nothing needs you.";
    case "denied": {
      const who = state.transient?.agent ? agentName(state.transient.agent) : "The agent";
      return state.transient?.kind === "plan"
        ? `You said no. ${who} won't start that plan.`
        : `You said no. ${who} won't run that.`;
    }
    case "timeout":
      return "No answer in time, so the question went back to your terminal.";
    case "error":
      return "Picket couldn't do that. Your terminal still works as usual.";
    case "offline":
      return "Picket's background service isn't running. Questions go to your terminal until it's back.";
    case "no-sessions":
      return "No coding agents are running. Start one in your terminal and Pip will keep watch.";
  }
}

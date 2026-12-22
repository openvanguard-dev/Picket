import { afterEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/svelte";
import { at, permission, plan, question, session, view } from "../fixtures";
import type { Snapshot } from "../protocol";
import { DEFAULT_SETTINGS, updateSettings } from "../settings";
import { MockTransport } from "../transport";
import Companion, { type CompanionHost } from "./Companion.svelte";

function stubHost(): CompanionHost & { calls: string[] } {
  const calls: string[] = [];
  return {
    calls,
    resize: vi.fn(() => calls.push("resize")),
    showPopover: vi.fn(() => calls.push("showPopover")),
    openMenu: vi.fn(() => calls.push("openMenu")),
    startDragging: vi.fn(() => calls.push("startDragging")),
    chirp: vi.fn(() => calls.push("chirp")),
  };
}

async function renderCompanion(snapshot: Snapshot) {
  const transport = new MockTransport({ snapshot });
  const host = stubHost();
  const r = render(Companion, { transport, host, retryMs: 60_000 });
  await waitFor(() => expect(r.container.querySelector("svg.pip")).not.toBeNull());
  return { ...r, transport, host };
}

afterEach(async () => {
  await updateSettings({ ...DEFAULT_SETTINGS });
  localStorage.clear();
});

describe("Companion Pip", () => {
  it("shows the oldest request with its exact command and answers it", async () => {
    const { transport } = await renderCompanion({
      sessions: [view("api-service", "needs-permission")],
      pending: [permission("p2", "api-service", at(5), "rm -rf build"), permission("p1", "api-service", at(0), "npm test")],
    });
    await screen.findByText("Psst! Claude wants to run a command.");
    expect(screen.getByText("$ npm test")).toBeInTheDocument();
    expect(screen.getByText("+1 waiting")).toBeInTheDocument();

    await fireEvent.click(screen.getByRole("button", { name: "Let it run" }));
    expect(transport.responses[0]).toEqual({ requestId: "p1", decision: { kind: "allow" } });
  });

  it("denies and hands back to the terminal", async () => {
    const { transport } = await renderCompanion({
      sessions: [view("api-service", "needs-permission")],
      pending: [permission("p1", "api-service", at(0))],
    });
    await fireEvent.click(await screen.findByRole("button", { name: "Not this time" }));
    expect(transport.responses[0].decision).toEqual({ kind: "deny" });
  });

  it("never offers one-click approval for input the bubble can't show in full", async () => {
    const edit = {
      ...permission("p1", "api-service", at(0)),
      permission: { tool: "Edit", input: { file_path: "/repo/.env", old_string: "a", new_string: "b" }, summary: "Edit /repo/.env" },
    };
    const mcp = {
      ...permission("p2", "api-service", at(1)),
      permission: { tool: "mcp__db__query", input: { sql: "DROP TABLE users" }, summary: "Use mcp__db__query" },
    };
    const odd = {
      ...permission("p3", "api-service", at(2)),
      permission: { tool: "Bash", input: { command: "ls", env: { LD_PRELOAD: "x" } }, summary: "Run: ls" },
    };
    for (const req of [edit, mcp, odd]) {
      const r = await renderCompanion({ sessions: [view("api-service", "needs-permission")], pending: [req] });
      await screen.findByText(/^Psst!/);
      expect(screen.queryByRole("button", { name: "Let it run" })).toBeNull();
      await fireEvent.click(screen.getByRole("button", { name: "Review it" }));
      expect(r.host.showPopover).toHaveBeenCalled();
      await fireEvent.click(screen.getByRole("button", { name: "Not this time" }));
      expect(r.transport.responses[0].decision).toEqual({ kind: "deny" });
      r.unmount();
    }
  });

  it("labels the bubble by the request it shows, not the overall state", async () => {
    const { container } = await renderCompanion({
      sessions: [view("web-app", "asking"), view("api-service", "needs-permission")],
      pending: [question("q1", "web-app", at(0)), permission("p1", "api-service", at(5))],
    });
    expect(await screen.findByText("Has a question")).toBeInTheDocument();
    expect(screen.queryByText("Needs your OK")).toBeNull();
    expect(container.querySelector("svg.pip")!.getAttribute("data-mood")).toBe("asking");
  });

  it("answers a simple question with one tap", async () => {
    const { transport } = await renderCompanion({
      sessions: [view("web-app", "asking")],
      pending: [question("q1", "web-app", new Date().toISOString())],
    });
    await fireEvent.click(await screen.findByRole("button", { name: "blue" }));
    expect(transport.responses[0]).toEqual({
      requestId: "q1",
      decision: { kind: "answer", answers: { "Which color?": "blue" } },
    });
  });

  it("sends multi-part questions and plans to the popover", async () => {
    const { host } = await renderCompanion({
      sessions: [view("web-app", "asking")],
      pending: [question("q1", "web-app", at(0), true)],
    });
    await fireEvent.click(await screen.findByRole("button", { name: "Open it" }));
    expect(host.showPopover).toHaveBeenCalled();
  });

  it("says a plan is ready", async () => {
    await renderCompanion({ sessions: [view("web-app", "plan-review")], pending: [plan("x1", "web-app", at(0))] });
    expect(await screen.findByText("Claude has a plan ready.")).toBeInTheDocument();
  });

  it("celebrates a finished turn: a bubble when Chatty, just a cheer when Quiet", async () => {
    const quiet = await renderCompanion({ sessions: [view("web-app", "working")], pending: [] });
    const done = { type: "event-added" as const, event: { id: "e", ts: at(1), session: session("web-app"), kind: "turn-done" as const } };
    quiet.transport.emit(done);
    await waitFor(() => expect(quiet.container.querySelector("svg.pip")!.getAttribute("data-mood")).toBe("done"));
    expect(screen.queryByText(/Ta-da!/)).toBeNull();
    quiet.unmount();

    await updateSettings({ talk: "chatty" });
    const chatty = await renderCompanion({ sessions: [view("web-app", "working")], pending: [] });
    chatty.transport.emit(done);
    expect(await screen.findByText("Ta-da! Claude finished in web-app.")).toBeInTheDocument();
  });

  it("poke gives a status round-up; double-click opens the popover; right-click opens the menu", async () => {
    const { host } = await renderCompanion({
      sessions: [view("api-service", "working"), view("infra", "working", "codex")],
      pending: [],
    });
    const pip = screen.getByRole("button", { name: /^Pip:/ });
    await fireEvent.click(pip);
    expect(await screen.findByText("Hi! I'm watching 2 sessions.")).toBeInTheDocument();
    expect(screen.getByText("infra · Codex")).toBeInTheDocument();
    await fireEvent.dblClick(pip);
    expect(host.showPopover).toHaveBeenCalled();
    await fireEvent.contextMenu(pip);
    expect(host.openMenu).toHaveBeenCalled();
  });

  it("shows subagents and output tokens on Pip, and the full breakdown on poke", async () => {
    const api = {
      ...view("api-service", "working"),
      activity: {
        subagentsRunning: 2,
        tokens: { input: 1_240, output: 18_420, cacheRead: 412_800, cacheWrite: 96_350, thinking: 5_120 },
      },
    };
    const infra = { ...view("infra", "working", "codex"), activity: { subagentsRunning: 1 } };
    const { transport } = await renderCompanion({ sessions: [api, infra], pending: [] });
    // One combined badge with a text label: Pip is never the only signal.
    expect(await screen.findByText("3 agents · 18.4k out")).toBeInTheDocument();
    const pip = screen.getByRole("button", { name: /3 subagents running, 18,420 output tokens/ });
    await fireEvent.click(pip);
    expect(
      await screen.findByText("2 subagents · in 1.2k · out 18.4k (thinking 5.1k) · cache read 413k · cache write 96.3k"),
    ).toBeInTheDocument();
    // Codex reports no tokens: only its subagents show.
    expect(screen.getByText("1 subagent")).toBeInTheDocument();

    // Live updates move the badge; the setting can turn it off.
    transport.emit({ type: "session-updated", session: { ...api, activity: { subagentsRunning: 0, tokens: api.activity.tokens } } });
    expect(await screen.findByText("1 agent · 18.4k out")).toBeInTheDocument();
    await updateSettings({ usage: "off" });
    await waitFor(() => expect(screen.queryByText("1 agent · 18.4k out")).toBeNull());
  });

  it("drags instead of poking when the pointer moves", async () => {
    const { host } = await renderCompanion({ sessions: [], pending: [] });
    const pip = screen.getByRole("button", { name: /^Pip:/ });
    await fireEvent.pointerDown(pip, { button: 0, screenX: 10, screenY: 10 });
    await fireEvent.pointerMove(pip, { screenX: 30, screenY: 12 });
    await fireEvent.click(pip);
    expect(host.startDragging).toHaveBeenCalled();
    expect(screen.queryByText(/I'm watching|Nothing to watch/)).toBeNull();
  });

  it("chirps for new requests only when Sounds is on, and follows the settings", async () => {
    const { transport, host, container } = await renderCompanion({ sessions: [view("a", "working")], pending: [] });
    transport.emit({ type: "request-added", request: permission("p1", "a", at(0)) });
    await screen.findByText("Psst! Claude wants to run a command.");
    expect(host.chirp).not.toHaveBeenCalled();

    await updateSettings({ sounds: true, corner: "top-left", animation: "still", opacity: 70 });
    transport.emit({ type: "request-added", request: permission("p2", "a", at(1)) });
    await waitFor(() => expect(host.chirp).toHaveBeenCalled());
    const root = container.querySelector(".companion") as HTMLElement;
    expect(root.dataset.motion).toBe("still");
    expect(root.classList.contains("top")).toBe(true);
    expect(root.classList.contains("left")).toBe(true);
    expect(root.style.getPropertyValue("--bubble-alpha")).toBe("70%");
  });

  it("reports its size so the window stays tight around Pip", async () => {
    const { host } = await renderCompanion({ sessions: [], pending: [] });
    await waitFor(() => expect(host.resize).toHaveBeenCalled());
  });
});

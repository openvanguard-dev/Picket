import { describe, expect, it } from "vitest";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/svelte";
import { demoSnapshot } from "../demo";
import { at, permission, plan, view } from "../fixtures";
import { MOOD_INFO } from "../moods";
import { MOODS, type Snapshot } from "../protocol";
import { MockTransport, type Transport } from "../transport";
import App from "./App.svelte";
import StateBadge from "./StateBadge.svelte";
import { get } from "svelte/store";
import { DEFAULT_SETTINGS, LOCAL_KEY, LocalSettingsBackend, initSettings, settings, updateSettings } from "../settings";

const headerPip = (c: HTMLElement) => c.querySelector("header :is(svg.pip, svg.pipa)");

async function renderApp(transport: Transport) {
  const r = render(App, { transport, retryMs: 60_000 });
  await waitFor(() => expect(r.container.querySelector("[data-mood]:not([data-mood='offline'])")).not.toBeNull());
  return r;
}

describe("accessibility: every state has a text label", () => {
  it.each(MOODS)("%s renders its required label and an icon", (mood) => {
    const { container } = render(StateBadge, { mood });
    expect(screen.getByText(MOOD_INFO[mood].label)).toBeInTheDocument();
    expect(container.querySelector("svg.ico")).not.toBeNull();
  });

  it("the header pairs the Pip mood with its label and hides Pip from assistive tech", async () => {
    const { container } = await renderApp(new MockTransport());
    const pip = headerPip(container)!;
    expect(pip.getAttribute("data-mood")).toBe("needs-permission");
    expect(pip.getAttribute("aria-hidden")).toBe("true");
    const status = within(container.querySelector("header")!).getByRole("status");
    expect(status).toHaveTextContent("Needs your OK");
  });

  it("every session row shows its state label", async () => {
    const { container } = await renderApp(new MockTransport());
    const rows = container.querySelectorAll("[data-session-id]");
    expect(rows).toHaveLength(3);
    for (const row of rows) {
      const pipMood = row.querySelector("svg.pip")!.getAttribute("data-mood")!;
      expect(row).toHaveTextContent(MOOD_INFO[pipMood as keyof typeof MOOD_INFO].label);
    }
  });
});

describe("App", () => {
  it("empty state shows a sleeping Pip and the No sessions label", async () => {
    const t = new MockTransport({ snapshot: { sessions: [], pending: [] } });
    const { container } = render(App, { transport: t });
    await waitFor(() => expect(container.querySelector('svg.pip[data-mood="no-sessions"]')).not.toBeNull());
    expect(screen.getByText("No sessions")).toBeInTheDocument();
    expect(screen.getByText(/No coding agents are running/)).toBeInTheDocument();
  });

  it("shows offline when the daemon can't be reached", async () => {
    const t: Transport = {
      snapshot: () => Promise.reject(new Error("no daemon")),
      respond: () => Promise.resolve(),
      onMessage: () => () => {},
    };
    const { container } = render(App, { transport: t, retryMs: 60_000 });
    await waitFor(() => expect(screen.getByText("Picket is offline")).toBeInTheDocument());
    expect(container.querySelector('svg.pip[data-mood="offline"]')).not.toBeNull();
    expect(screen.getByText(/Questions go to your terminal/)).toBeInTheDocument();
  });

  it("renders the demo queue oldest first with a pending count", async () => {
    const { container } = await renderApp(new MockTransport());
    const ids = [...container.querySelectorAll("[data-card]")].map((c) => c.getAttribute("data-request-id"));
    expect(ids).toEqual(["req-question-web", "req-permission-api"]);
    expect(screen.getByTestId("pending-count")).toHaveTextContent("2 waiting");
  });

  it("allowing removes the card and sends the decision through the transport", async () => {
    const t = new MockTransport();
    const { container } = await renderApp(t);
    const card = container.querySelector<HTMLElement>('[data-request-id="req-permission-api"]')!;
    await fireEvent.click(within(card).getByRole("button", { name: "Allow" }));
    expect(t.responses).toEqual([{ requestId: "req-permission-api", decision: { kind: "allow" } }]);
    await waitFor(() => expect(container.querySelector('[data-request-id="req-permission-api"]')).toBeNull());
    expect(screen.getByTestId("pending-count")).toHaveTextContent("1 waiting");
  });

  it("a deny shows the Denied mood briefly", async () => {
    const t = new MockTransport();
    const { container } = await renderApp(t);
    const card = container.querySelector<HTMLElement>('[data-request-id="req-permission-api"]')!;
    await fireEvent.keyDown(card, { key: "d" });
    await fireEvent.click(within(card).getByRole("button", { name: "Deny" }));
    await waitFor(() => expect(headerPip(container)!.getAttribute("data-mood")).toBe("denied"));
    expect(within(container.querySelector("header")!).getByText("Denied")).toBeInTheDocument();
  });

  it("a failed respond keeps the card and raises the error mood", async () => {
    const t = new MockTransport({ failRespond: true });
    const { container } = await renderApp(t);
    const card = container.querySelector<HTMLElement>('[data-request-id="req-permission-api"]')!;
    await fireEvent.click(within(card).getByRole("button", { name: "Allow" }));
    await waitFor(() => expect(within(card).getByRole("alert")).toHaveTextContent(/Answer in your terminal/));
    expect(headerPip(container)!.getAttribute("data-mood")).toBe("error");
    expect(screen.getByText("Something went wrong")).toBeInTheDocument();
  });

  it("reacts to pushed messages", async () => {
    const t = new MockTransport({ snapshot: { sessions: [view("docs", "working")], pending: [] } });
    const { container } = await renderApp(t);
    expect(headerPip(container)!.getAttribute("data-mood")).toBe("working");
    t.emit({ type: "request-added", request: plan("p1", "docs", at(0)) });
    await waitFor(() => expect(headerPip(container)!.getAttribute("data-mood")).toBe("plan-review"));
    expect(screen.getAllByText("Plan ready for review").length).toBeGreaterThan(0);
  });
});

describe("keyboard navigation", () => {
  const three = (): Snapshot => ({
    sessions: [view("a", "needs-permission")],
    pending: [permission("r1", "a", at(1)), permission("r2", "a", at(2)), permission("r3", "a", at(3))],
  });

  it("j/k and arrow keys move focus between cards", async () => {
    const { container } = await renderApp(new MockTransport({ snapshot: three() }));
    const cards = () => [...container.querySelectorAll<HTMLElement>("[data-card]")];
    await fireEvent.keyDown(document.body, { key: "j" });
    expect(cards()[0]).toHaveFocus();
    await fireEvent.keyDown(cards()[0], { key: "j" });
    expect(cards()[1]).toHaveFocus();
    await fireEvent.keyDown(cards()[1], { key: "ArrowDown" });
    expect(cards()[2]).toHaveFocus();
    await fireEvent.keyDown(cards()[2], { key: "ArrowDown" });
    expect(cards()[2]).toHaveFocus(); // stays on the last card
    await fireEvent.keyDown(cards()[2], { key: "k" });
    expect(cards()[1]).toHaveFocus();
    await fireEvent.keyDown(cards()[1], { key: "ArrowUp" });
    expect(cards()[0]).toHaveFocus();
  });

  it("a on the focused card allows only that request, and focus moves to the next card", async () => {
    const t = new MockTransport({ snapshot: three() });
    const { container } = await renderApp(t);
    await fireEvent.keyDown(document.body, { key: "j" });
    await fireEvent.keyDown(document.activeElement!, { key: "j" });
    await fireEvent.keyDown(document.activeElement!, { key: "a" });
    expect(t.responses).toEqual([{ requestId: "r2", decision: { kind: "allow" } }]);
    await waitFor(() => expect(container.querySelectorAll("[data-card]")).toHaveLength(2));
    await waitFor(() => expect(document.activeElement?.getAttribute("data-request-id")).toBe("r3"));
  });

  it("j typed in a text field does not move focus", async () => {
    const { container } = await renderApp(new MockTransport({ snapshot: three() }));
    const card = container.querySelector<HTMLElement>("[data-card]")!;
    await fireEvent.keyDown(card, { key: "d" });
    const field = within(card).getByLabelText("Tell Claude why (optional)");
    field.focus();
    await fireEvent.keyDown(field, { key: "j" });
    expect(field).toHaveFocus();
  });
});

describe("demo data", () => {
  it("has 3 sessions across 2 agents", () => {
    const s = demoSnapshot();
    expect(s.sessions).toHaveLength(3);
    expect(new Set(s.sessions.map((x) => x.agent))).toEqual(new Set(["claude", "codex"]));
  });
});

describe("Appearance panel", () => {
  const appearanceButton = () => screen.getByRole("button", { name: "Appearance" });

  it("applies the chosen meerkat outfit to every Pip and saves it", async () => {
    localStorage.clear();
    await initSettings(new LocalSettingsBackend());
    const { container } = await renderApp(new MockTransport());
    expect(headerPip(container)!.getAttribute("data-skin")).toBe("nightwatch");

    await fireEvent.click(appearanceButton());
    expect(appearanceButton()).toHaveAttribute("aria-expanded", "true");
    const themes = screen.getByRole("group", { name: /Outfit/ });
    expect(within(themes).getAllByRole("radio")).toHaveLength(6);
    expect(screen.queryByRole("group", { name: /Theme/ })).toBeNull();

    await fireEvent.click(within(themes).getByLabelText(/Vanguard/));
    await waitFor(() => expect(get(settings).skin).toBe("vanguard"));
    expect(JSON.parse(localStorage.getItem(LOCAL_KEY)!).skin).toBe("vanguard");
    expect(headerPip(container)!.getAttribute("data-skin")).toBe("vanguard");

    await fireEvent.click(screen.getByRole("button", { name: "Done" }));
    await waitFor(() => expect(appearanceButton()).toHaveFocus());
    for (const pip of container.querySelectorAll("svg.pip")) {
      expect(pip.getAttribute("data-skin")).toBe("vanguard");
    }
    // The theme never changes what a state means.
    expect(within(container.querySelector("header")!).getByRole("status")).toHaveTextContent("Needs your OK");
    await updateSettings({ ...DEFAULT_SETTINGS });
    localStorage.clear();
  });

  it("switches every Pip to an anime character and themes it, without changing what a state means", async () => {
    localStorage.clear();
    await initSettings(new LocalSettingsBackend());
    const { container } = await renderApp(new MockTransport());
    await fireEvent.click(appearanceButton());
    const characters = screen.getByRole("group", { name: "Character" });
    expect(within(characters).getAllByRole("radio")).toHaveLength(7);

    await fireEvent.click(within(characters).getByLabelText(/Action ♀/));
    await waitFor(() => expect(get(settings).character).toBe("action-f"));
    expect(screen.queryByRole("group", { name: /Outfit/ })).toBeNull();
    const themes = screen.getByRole("group", { name: /Theme/ });
    expect(within(themes).getAllByRole("radio")).toHaveLength(3);
    await fireEvent.click(within(themes).getByLabelText(/Frost/));
    await waitFor(() => expect(get(settings).theme).toBe("frost"));
    expect(JSON.parse(localStorage.getItem(LOCAL_KEY)!)).toMatchObject({ character: "action-f", theme: "frost" });

    await fireEvent.click(screen.getByRole("button", { name: "Done" }));
    const pip = headerPip(container)!;
    expect(pip.classList.contains("pipa")).toBe(true);
    expect(pip.getAttribute("data-character")).toBe("action-f");
    expect(pip.getAttribute("data-theme")).toBe("frost");
    expect(pip.getAttribute("data-mood")).toBe("needs-permission");
    expect(container.querySelector("svg.pip")).toBeNull();
    expect(within(container.querySelector("header")!).getByRole("status")).toHaveTextContent("Needs your OK");
    await updateSettings({ ...DEFAULT_SETTINGS });
    localStorage.clear();
  });

  it("shows Companion options only for the Companion style, and saves the background", async () => {
    await initSettings(new LocalSettingsBackend());
    await renderApp(new MockTransport());
    await fireEvent.click(appearanceButton());
    expect(screen.queryByRole("group", { name: "Companion" })).toBeNull();

    await fireEvent.click(screen.getByLabelText(/Companion/, { selector: "input[name=style]" }));
    await waitFor(() => expect(screen.getByRole("group", { name: "Companion" })).toBeInTheDocument());
    await fireEvent.click(screen.getByLabelText("Top left"));
    await fireEvent.input(screen.getByLabelText("Opacity"), { target: { value: "70" } });
    await fireEvent.click(screen.getByRole("switch", { name: /Frosted glass/ }));
    const s = get(settings);
    expect([s.style, s.corner, s.opacity, s.frosted]).toEqual(["companion", "top-left", 70, false]);
    await updateSettings({ ...DEFAULT_SETTINGS });
    localStorage.clear();
  });

  it("pauses card shortcuts while open and closes on Escape", async () => {
    const transport = new MockTransport();
    await renderApp(transport);
    await fireEvent.click(appearanceButton());
    await fireEvent.keyDown(window, { key: "a" });
    expect(transport.responses).toHaveLength(0);

    const radio = screen.getAllByRole("radio")[0];
    await fireEvent.keyDown(radio, { key: "Escape" });
    await waitFor(() => expect(screen.queryByRole("group", { name: "Character" })).toBeNull());
    expect(appearanceButton()).toHaveAttribute("aria-expanded", "false");
  });
});

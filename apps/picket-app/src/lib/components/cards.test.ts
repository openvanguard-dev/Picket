import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen } from "@testing-library/svelte";
import { at, permission, plan, question, T0 } from "../fixtures";
import PermissionCard from "./PermissionCard.svelte";
import PlanCard from "./PlanCard.svelte";
import QuestionCard from "./QuestionCard.svelte";

describe("PermissionCard", () => {
  const req = permission("r1", "api-service", at(0), "rm -rf ./build && npm run build");

  it("shows plain copy and the exact command in mono", () => {
    render(PermissionCard, { request: req, now: T0 + 12_000, onrespond: vi.fn() });
    expect(screen.getByText("Needs your OK")).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Claude wants to run a command in api-service" })).toBeInTheDocument();
    expect(screen.getByLabelText("Command")).toHaveTextContent("rm -rf ./build && npm run build");
    expect(screen.getByText("Waiting 12s")).toBeInTheDocument();
  });

  it("Allow sends {kind: allow}", async () => {
    const onrespond = vi.fn();
    render(PermissionCard, { request: req, now: T0, onrespond });
    await fireEvent.click(screen.getByRole("button", { name: "Allow" }));
    expect(onrespond).toHaveBeenCalledWith({ kind: "allow" });
    expect(JSON.stringify(onrespond.mock.calls[0][0])).toBe('{"kind":"allow"}');
  });

  it("never pre-focuses Allow", () => {
    render(PermissionCard, { request: req, now: T0, onrespond: vi.fn() });
    expect(screen.getByRole("button", { name: "Allow" })).not.toHaveFocus();
  });

  it("Deny asks for an optional note, then sends {kind: deny} without a message", async () => {
    const onrespond = vi.fn();
    render(PermissionCard, { request: req, now: T0, onrespond });
    await fireEvent.click(screen.getByRole("button", { name: "Deny" }));
    expect(onrespond).not.toHaveBeenCalled();
    const field = screen.getByLabelText("Tell Claude why (optional)");
    expect(field).toHaveFocus();
    await fireEvent.click(screen.getByRole("button", { name: "Deny" }));
    expect(JSON.stringify(onrespond.mock.calls[0][0])).toBe('{"kind":"deny"}');
  });

  it("Deny with a note sends the message", async () => {
    const onrespond = vi.fn();
    render(PermissionCard, { request: req, now: T0, onrespond });
    await fireEvent.click(screen.getByRole("button", { name: "Deny" }));
    const field = screen.getByLabelText("Tell Claude why (optional)");
    await fireEvent.input(field, { target: { value: "  use the staging db  " } });
    await fireEvent.submit(field.closest("form")!);
    expect(onrespond).toHaveBeenCalledWith({ kind: "deny", message: "use the staging db" });
  });

  it("Escape in the note cancels the deny", async () => {
    render(PermissionCard, { request: req, now: T0, onrespond: vi.fn() });
    await fireEvent.click(screen.getByRole("button", { name: "Deny" }));
    await fireEvent.keyDown(screen.getByLabelText("Tell Claude why (optional)"), { key: "Escape" });
    expect(screen.getByRole("button", { name: "Allow" })).toBeInTheDocument();
  });

  it("Answer in terminal sends {kind: defer}", async () => {
    const onrespond = vi.fn();
    render(PermissionCard, { request: req, now: T0, onrespond });
    await fireEvent.click(screen.getByRole("button", { name: "Answer in terminal" }));
    expect(onrespond).toHaveBeenCalledWith({ kind: "defer" });
  });

  it("shortcuts: a allows, t defers, d opens the note", async () => {
    const onrespond = vi.fn();
    const { container } = render(PermissionCard, { request: req, now: T0, onrespond });
    const card = container.querySelector<HTMLElement>("[data-card]")!;
    await fireEvent.keyDown(card, { key: "a" });
    expect(onrespond).toHaveBeenLastCalledWith({ kind: "allow" });
    await fireEvent.keyDown(card, { key: "t" });
    expect(onrespond).toHaveBeenLastCalledWith({ kind: "defer" });
    await fireEvent.keyDown(card, { key: "d" });
    expect(screen.getByLabelText("Tell Claude why (optional)")).toBeInTheDocument();
    expect(onrespond).toHaveBeenCalledTimes(2);
  });

  it("typing 'a' or 't' in the deny note does not allow or defer", async () => {
    const onrespond = vi.fn();
    render(PermissionCard, { request: req, now: T0, onrespond });
    await fireEvent.click(screen.getByRole("button", { name: "Deny" }));
    const field = screen.getByLabelText("Tell Claude why (optional)");
    for (const key of ["a", "t", "d", "j"]) await fireEvent.keyDown(field, { key });
    expect(onrespond).not.toHaveBeenCalled();
  });

  it("Cmd+A is left to the system", async () => {
    const onrespond = vi.fn();
    const { container } = render(PermissionCard, { request: req, now: T0, onrespond });
    await fireEvent.keyDown(container.querySelector("[data-card]")!, { key: "a", metaKey: true });
    expect(onrespond).not.toHaveBeenCalled();
  });

  it("shows the full JSON input for non-Bash tools", () => {
    const write = {
      ...req,
      permission: { tool: "Write", input: { file_path: "/x/y.ts", content: "hi" }, summary: "Write /x/y.ts" },
    };
    render(PermissionCard, { request: write, now: T0, onrespond: vi.fn() });
    expect(screen.getByRole("heading")).toHaveTextContent("Claude wants to edit a file in api-service");
    expect(screen.getByLabelText("Tool input").textContent).toBe(JSON.stringify(write.permission.input, null, 2));
  });
});

describe("QuestionCard", () => {
  it("single select: sends the chosen label keyed by question text", async () => {
    const onrespond = vi.fn();
    render(QuestionCard, { request: question("q1", "web-app", at(0)), now: T0, onrespond });
    expect(screen.getByText("Has a question")).toBeInTheDocument();
    const send = screen.getByRole("button", { name: "Send answer" });
    expect(send).toBeDisabled();
    await fireEvent.click(screen.getByRole("radio", { name: /green/ }));
    expect(send).toBeEnabled();
    await fireEvent.click(send);
    expect(onrespond).toHaveBeenCalledWith({ kind: "answer", answers: { "Which color?": "green" } });
  });

  it("single select with Other sends the free text", async () => {
    const onrespond = vi.fn();
    render(QuestionCard, { request: question("q1", "web-app", at(0)), now: T0, onrespond });
    await fireEvent.click(screen.getByRole("radio", { name: /red/ }));
    await fireEvent.click(screen.getByRole("radio", { name: "Other" }));
    expect(screen.getByRole("button", { name: "Send answer" })).toBeDisabled();
    await fireEvent.input(screen.getByLabelText("Other answer for: Which color?"), {
      target: { value: "teal, please" },
    });
    await fireEvent.click(screen.getByRole("button", { name: "Send answer" }));
    expect(onrespond).toHaveBeenCalledWith({ kind: "answer", answers: { "Which color?": "teal, please" } });
  });

  it("typing in Other selects it", async () => {
    const onrespond = vi.fn();
    render(QuestionCard, { request: question("q1", "web-app", at(0)), now: T0, onrespond });
    await fireEvent.click(screen.getByRole("radio", { name: /blue/ }));
    await fireEvent.input(screen.getByLabelText("Other answer for: Which color?"), { target: { value: "teal" } });
    expect(screen.getByRole("radio", { name: "Other" })).toBeChecked();
    expect(screen.getByRole("radio", { name: /blue/ })).not.toBeChecked();
  });

  it("multi select: joins labels in option order with ', ' and appends Other", async () => {
    const onrespond = vi.fn();
    render(QuestionCard, { request: question("q1", "web-app", at(0), true), now: T0, onrespond });
    await fireEvent.click(screen.getByRole("checkbox", { name: /blue/ }));
    await fireEvent.click(screen.getByRole("checkbox", { name: /red/ }));
    await fireEvent.click(screen.getByRole("checkbox", { name: "Other" }));
    await fireEvent.input(screen.getByLabelText("Other answer for: Which color?"), { target: { value: "teal" } });
    await fireEvent.click(screen.getByRole("button", { name: "Send answer" }));
    expect(onrespond).toHaveBeenCalledWith({ kind: "answer", answers: { "Which color?": "red, blue, teal" } });
  });

  it("Enter sends the answer; t answers in terminal", async () => {
    const onrespond = vi.fn();
    const { container } = render(QuestionCard, { request: question("q1", "web-app", at(0)), now: T0, onrespond });
    const card = container.querySelector<HTMLElement>("[data-card]")!;
    await fireEvent.keyDown(card, { key: "Enter" });
    expect(onrespond).not.toHaveBeenCalled(); // nothing chosen yet
    const radio = screen.getByRole("radio", { name: /red/ });
    await fireEvent.click(radio);
    await fireEvent.keyDown(radio, { key: "Enter" });
    expect(onrespond).toHaveBeenLastCalledWith({ kind: "answer", answers: { "Which color?": "red" } });
    await fireEvent.keyDown(card, { key: "t" });
    expect(onrespond).toHaveBeenLastCalledWith({ kind: "defer" });
  });

  it("Enter in the Other field sends once; 't' typed there is just text", async () => {
    const onrespond = vi.fn();
    render(QuestionCard, { request: question("q1", "web-app", at(0)), now: T0, onrespond });
    const field = screen.getByLabelText("Other answer for: Which color?");
    await fireEvent.keyDown(field, { key: "t" });
    expect(onrespond).not.toHaveBeenCalled();
    await fireEvent.input(field, { target: { value: "teal" } });
    await fireEvent.keyDown(field, { key: "Enter" });
    expect(onrespond).toHaveBeenCalledTimes(1);
    expect(onrespond).toHaveBeenCalledWith({ kind: "answer", answers: { "Which color?": "teal" } });
  });

  it("answers every question in a multi-question request", async () => {
    const onrespond = vi.fn();
    const req = question("q1", "web-app", at(0));
    req.question!.questions.push({
      question: "Which size?",
      multiSelect: false,
      options: [{ label: "S" }, { label: "L" }],
    });
    render(QuestionCard, { request: req, now: T0, onrespond });
    await fireEvent.click(screen.getByRole("radio", { name: /red/ }));
    expect(screen.getByRole("button", { name: "Send answer" })).toBeDisabled();
    await fireEvent.click(screen.getByRole("radio", { name: "L" }));
    await fireEvent.click(screen.getByRole("button", { name: "Send answer" }));
    expect(onrespond).toHaveBeenCalledWith({
      kind: "answer",
      answers: { "Which color?": "red", "Which size?": "L" },
    });
  });
});

describe("PlanCard", () => {
  it("shows the markdown as-is and approves / rejects", async () => {
    const onrespond = vi.fn();
    render(PlanCard, { request: plan("p1", "api-service", at(0)), now: T0, onrespond });
    expect(screen.getByText("Plan ready for review")).toBeInTheDocument();
    expect(screen.getByLabelText("Plan").textContent).toBe("# Plan\n1. Add a table\n2. Write tests");
    await fireEvent.click(screen.getByRole("button", { name: "Approve" }));
    expect(onrespond).toHaveBeenLastCalledWith({ kind: "allow" });
    await fireEvent.click(screen.getByRole("button", { name: "Reject" }));
    await fireEvent.input(screen.getByLabelText("Tell Claude why (optional)"), { target: { value: "smaller steps" } });
    await fireEvent.click(screen.getByRole("button", { name: "Reject" }));
    expect(onrespond).toHaveBeenLastCalledWith({ kind: "deny", message: "smaller steps" });
  });
});

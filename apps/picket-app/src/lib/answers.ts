// Turns the question form's selections into the `answers` map of an `answer` Decision.
import type { Question } from "./protocol";

export interface QuestionPick {
  /** Chosen option labels (one for single-select). */
  labels: string[];
  /** "Other" is selected. */
  other: boolean;
  /** Free text typed for "Other". */
  otherText: string;
}

export const emptyPick = (): QuestionPick => ({ labels: [], other: false, otherText: "" });

/** The answer for one question, or null while it is incomplete. */
export function answerFor(q: Question, pick: QuestionPick): string | null {
  const text = pick.otherText.trim();
  if (q.multiSelect) {
    // Keep the agent's option order, then the free text.
    const parts = q.options.map((o) => o.label).filter((l) => pick.labels.includes(l));
    if (pick.other) {
      if (!text) return null;
      parts.push(text);
    }
    return parts.length ? parts.join(", ") : null;
  }
  if (pick.other) return text || null;
  return pick.labels[0] ?? null;
}

/** Question text → answer for every question, or null if any is incomplete. */
export function buildAnswers(questions: Question[], picks: QuestionPick[]): Record<string, string> | null {
  const answers: Record<string, string> = {};
  for (const [i, q] of questions.entries()) {
    const a = answerFor(q, picks[i] ?? emptyPick());
    if (a === null) return null;
    answers[q.question] = a;
  }
  return answers;
}

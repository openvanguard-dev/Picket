// The state → label → icon → colour-role table from spec/ui-guidelines.md §1.1.
// Labels are the required text labels; every mood shown in the UI carries one.
import type { Mood, SessionState } from "./protocol";

export type Tone = "fog" | "dawn" | "lantern" | "green" | "red";

export interface MoodInfo {
  label: string;
  tone: Tone;
}

export const MOOD_INFO: Record<Mood, MoodInfo> = {
  idle: { label: "Watching", tone: "fog" },
  working: { label: "Working", tone: "dawn" },
  "needs-permission": { label: "Needs your OK", tone: "lantern" },
  asking: { label: "Has a question", tone: "lantern" },
  "plan-review": { label: "Plan ready for review", tone: "lantern" },
  done: { label: "Done", tone: "green" },
  denied: { label: "Denied", tone: "red" },
  timeout: { label: "Timed out", tone: "fog" },
  error: { label: "Something went wrong", tone: "red" },
  offline: { label: "Picket is offline", tone: "fog" },
  "no-sessions": { label: "No sessions", tone: "fog" },
};

/** Moods that need the user. Only these use the lantern accent or notify. */
export const ATTENTION_MOODS: readonly Mood[] = ["needs-permission", "asking", "plan-review"];

/** Session state → Pip mood. `ended` sessions are not shown, so they never get here. */
export function sessionMood(state: SessionState): Mood {
  return state === "ended" ? "idle" : state;
}

/**
 * 16 px line icons, drawn in currentColor. Copied from the reference set in
 * design/build-gallery.mjs (the gallery is generated, so it has no separate icon file).
 */
export const ICON_PATHS: Record<Mood, string> = {
  idle: '<path d="M1.5 8s2.4-4.5 6.5-4.5S14.5 8 14.5 8 12.1 12.5 8 12.5 1.5 8 1.5 8Z"/><circle cx="8" cy="8" r="2"/>',
  working:
    '<circle cx="3.5" cy="8" r="1.1" class="dot"/><circle cx="8" cy="8" r="1.1" class="dot"/><circle cx="12.5" cy="8" r="1.1" class="dot"/>',
  "needs-permission":
    '<path d="M6 3.5a2 2 0 0 1 4 0"/><rect x="4.5" y="4.5" width="7" height="8.5" rx="1.8"/><path d="M8 7v3"/><path d="M5 15h6"/>',
  asking:
    '<circle cx="8" cy="8" r="6.5"/><path d="M6.2 6.3a1.9 1.9 0 1 1 2.6 1.8c-.5.2-.8.6-.8 1.2v.4"/><circle cx="8" cy="11.6" r=".6" class="dot"/>',
  "plan-review":
    '<path d="M4 2.5h8.5v9a2 2 0 0 1-2 2H3.5"/><path d="M4 2.5a1.5 1.5 0 0 0-1.5 1.5v1.5H4"/><path d="M3.5 13.5a2 2 0 0 0 2-2V2.5"/><path d="M7.5 6h3M7.5 8.5h3"/>',
  done: '<path d="M3 8.5l3.2 3L13 4.5"/>',
  denied:
    '<path d="M5 8V3.5a1 1 0 0 1 2 0V7M7 7V2.5a1 1 0 0 1 2 0V7M9 7V3.5a1 1 0 0 1 2 0V9c0 3-1.8 5-4.3 5-2 0-3-1.2-4-3l-1-2a1 1 0 0 1 1.7-1L5 9.5"/>',
  timeout: '<path d="M4 1.5h8M4 14.5h8"/><path d="M5 1.5v2.5L8 8 5 12v2.5M11 1.5v2.5L8 8l3 4v2.5"/>',
  error: '<path d="M8 2 14.5 13.5h-13Z"/><path d="M8 6.5v3"/><circle cx="8" cy="11.6" r=".6" class="dot"/>',
  offline:
    '<path d="M2 14c1.5 0 2-2 3.5-2"/><rect x="5.5" y="9.5" width="3" height="5" rx="1" transform="rotate(-45 7 12)"/><path d="M9.5 8.5l1.5-1.5M10.8 4.8 12.5 3M11.2 9.2 13 7.5"/><path d="M9 3.5 12.5 7"/>',
  "no-sessions": '<path d="M13 9.5A5.5 5.5 0 0 1 6.5 3a5.5 5.5 0 1 0 6.5 6.5Z"/>',
};

// Keyboard helpers shared by the queue and the cards.

/** True when typing goes into this element, so single-letter shortcuts must not fire. */
export function isEditable(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  if (target.isContentEditable) return true;
  if (target instanceof HTMLTextAreaElement || target instanceof HTMLSelectElement) return true;
  if (target instanceof HTMLInputElement) {
    // Radios and checkboxes take no text, so shortcuts still work on them.
    return target.type !== "radio" && target.type !== "checkbox";
  }
  return false;
}

/** A shortcut key pressed with Cmd/Ctrl/Alt belongs to the system, not to us. */
export function hasModifier(e: KeyboardEvent): boolean {
  return e.metaKey || e.ctrlKey || e.altKey;
}

/** Card-level shortcut for this key, if any: a = allow, d = deny, t = answer in terminal. */
export function cardShortcut(e: KeyboardEvent): "allow" | "deny" | "terminal" | null {
  if (hasModifier(e) || isEditable(e.target)) return null;
  switch (e.key) {
    case "a":
      return "allow";
    case "d":
      return "deny";
    case "t":
      return "terminal";
    default:
      return null;
  }
}

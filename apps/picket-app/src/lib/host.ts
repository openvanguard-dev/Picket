// Window and audio actions for the companion view. Tauri commands inside the app;
// harmless stand-ins in a plain browser (pnpm dev) and tests.
import { invoke, isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { CompanionHost } from "./components/Companion.svelte";

let audio: AudioContext | undefined;

/** A soft two-note chirp. Browsers may block audio until the first click; that's fine. */
export function chirp(): void {
  try {
    audio ??= new AudioContext();
    const t = audio.currentTime;
    for (const [i, freq] of [880, 1320].entries()) {
      const osc = audio.createOscillator();
      const gain = audio.createGain();
      osc.type = "sine";
      osc.frequency.value = freq;
      gain.gain.setValueAtTime(0, t + i * 0.09);
      gain.gain.linearRampToValueAtTime(0.08, t + i * 0.09 + 0.02);
      gain.gain.exponentialRampToValueAtTime(0.0001, t + i * 0.09 + 0.16);
      osc.connect(gain).connect(audio.destination);
      osc.start(t + i * 0.09);
      osc.stop(t + i * 0.09 + 0.18);
    }
  } catch {
    // No audio available: stay quiet.
  }
}

export function createHost(): CompanionHost {
  if (!isTauri()) {
    return { resize() {}, showPopover() {}, openMenu() {}, startDragging() {}, chirp };
  }
  return {
    resize: (width, height) => void invoke("companion_resize", { width, height }).catch(() => {}),
    showPopover: () => void invoke("show_popover").catch(() => {}),
    openMenu: () => void invoke("companion_menu").catch(() => {}),
    startDragging: () => void getCurrentWindow().startDragging().catch(() => {}),
    chirp,
  };
}

/** Which view this window shows: the companion window, or the popover. */
export function currentView(): "companion" | "popover" {
  if (isTauri()) return getCurrentWindow().label === "companion" ? "companion" : "popover";
  return new URLSearchParams(location.search).get("view") === "companion" ? "companion" : "popover";
}

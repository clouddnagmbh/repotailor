// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 8, strand F: AI at the place of the task. One `AiInline` per window runs the two Free tasks
// (suggest a commit message, explain) the way the owner asked for them:
//
// - every call shows a small consent popover at the place (destination, model, size, masked
//   secrets, "Show what is sent") with one "Send"; no dialog, no "Use message" step (decision 4);
// - a suggested message streams into the commit message field, Esc or ⌘Z puts the old text back;
// - an explanation streams into the inspector tab "Explain" (a dialog while the window has no
//   inspector).
//
// The core path stays the only one: `ai.preview` shows exactly what `ai.run` sends, `confirmPreview`
// records the confirmation, masking, the policy (`ai.enabled`, device off, a policy source) and an
// override's destination are the core's and unchanged. This file never sees a key.

import { PreviewDialog, nextCallId } from "@tailor-kit/ai-ui";
import type { GitDialog } from "@tailor-kit/git-ui";

import { BackendError, type Backend } from "../commands/backend";
import { matchShortcut, shortcut } from "../shortcuts";
import type { AiPreview, AiTask } from "../commands/types";
import ExplainDialog from "./ExplainDialog.svelte";

/** What the controller needs from the window (`AppState` satisfies it). */
export interface AiHostApp {
  backend: Pick<Backend, "kind" | "ai">;
  showDialog(dialog: GitDialog): Promise<unknown>;
}

/** What a commit box offers the sparkle: the message field and what the commit would contain. */
export interface SuggestTarget {
  message: { get(): string; set(text: string): void };
  /** Repository-relative paths (leading `/`) the commit would contain; empty: everything. */
  paths: readonly string[];
  staged?: boolean;
}

/** Where a popover sits: an element, a rectangle, or nowhere (top centre). */
export type Anchor = HTMLElement | DOMRect | null;

export interface ConsentRequest {
  preview: AiPreview;
  title: string;
  anchor: Anchor;
  /** `send`, `cancel`, or `show` (open the raw call). */
  settle(decision: "send" | "cancel" | "show"): void;
}

export interface Notice {
  kind: "setup" | "off" | "device-off" | "error";
  text: string;
  anchor: Anchor;
}

export type ExplainStatus = "idle" | "running" | "done" | "error";

export interface ExplainState {
  status: ExplainStatus;
  title: string;
  text: string;
  message: string;
}

/** The event that asks the window to show the inspector's tab "Explain". A shell with an inspector
 *  calls `preventDefault()` (it handled it); otherwise the answer opens in a dialog. */
export const REVEAL_EVENT = "repotailor:reveal-inspector";
/** The event of the sparkle in the context bar: open the palette on the AI actions of the
 *  selection (`detail.group` is `"ai"`). The palette calls `preventDefault()` when it opened. */
export const PALETTE_EVENT = "repotailor:open-palette";

const idle = (): ExplainState => ({ status: "idle", title: "", text: "", message: "" });

const messageOf = (e: unknown) => BackendError.from(e).message;

export class AiInline {
  /** AI is set up and allowed here; what shows or hides the sparkles. */
  configured = $state(false);
  /** `asking`: waiting for the consent; `running`: the call streams. */
  phase = $state<"idle" | "asking" | "running">("idle");
  /** Which task is in `phase`. */
  task = $state<"suggest" | "explain" | null>(null);
  consent = $state<ConsentRequest | null>(null);
  notice = $state<Notice | null>(null);
  explain = $state<ExplainState>(idle());
  setupOpen = $state(false);
  /** The commit box the sparkle and ⌘⇧G act on (set by the box, null when none is shown). */
  target: SuggestTarget | null = null;
  /** What ⌘⇧E does (set by the extension: explain the selection). */
  onExplainKey: (() => void) | null = null;

  #callId: string | null = null;
  /** The message before a suggestion, and what the suggestion wrote, for Esc and ⌘Z. */
  #restore: { original: string; text: string; set(text: string): void } | null = null;
  #stopped = false;
  #listening = false;
  #lastPointer: { el: Element; at: number } | null = null;

  constructor(readonly app: AiHostApp) {
    void this.refresh();
  }

  get busy(): boolean {
    return this.phase !== "idle";
  }

  /** Reads whether AI is set up and allowed; `false` on any failure (nothing is shown then). */
  async refresh(): Promise<boolean> {
    try {
      const ai = this.app.backend.ai;
      const settings = await ai.settings();
      const policy = await ai.policy();
      this.configured = !!settings && settings.profiles.length > 0 && !policy.file_off && !policy.device_off;
    } catch {
      this.configured = false;
    }
    return this.configured;
  }

  /** Starts the keyboard handling (Esc/⌘Z for a suggestion) and remembers where the user pressed,
   *  so a popover opens at the button that was clicked. Idempotent. */
  listen(): void {
    if (this.#listening || typeof window === "undefined") return;
    this.#listening = true;
    window.addEventListener("pointerdown", (e) => {
      if (e.target instanceof Element) this.#lastPointer = { el: e.target, at: Date.now() };
    }, true);
    window.addEventListener("keydown", (e) => this.#key(e), true);
  }

  /** The button the user just pressed, or the focused element, as the place for a popover. */
  anchorHere(): Anchor {
    const p = this.#lastPointer;
    if (p && Date.now() - p.at < 1500 && p.el.isConnected) {
      const b = p.el.closest("button, [role=button], [role=menuitem]");
      if (b instanceof HTMLElement) return b;
    }
    const active = typeof document !== "undefined" ? document.activeElement : null;
    return active instanceof HTMLElement && active !== document.body ? active : null;
  }

  // ---- the two tasks ----

  /** ✨ in the commit message field. While a call runs, it stops it. */
  async suggest(target: SuggestTarget | null = this.target, anchor: Anchor = this.anchorHere()): Promise<void> {
    if (this.phase === "running" && this.task === "suggest") return this.stop();
    if (this.busy || !target) return;
    this.phase = "asking";
    this.task = "suggest";
    this.#restore = null;
    this.#stopped = false;
    const original = target.message.get();
    const task: AiTask = { task: "commit-message", paths: target.paths.length > 0 ? [...target.paths] : undefined, staged: target.staged ?? false };
    try {
      if (!(await this.#ask(task, "Suggest a commit message", anchor))) return;
      this.phase = "running";
      let streamed = "";
      const id = (this.#callId = nextCallId());
      try {
        const result = await this.app.backend.ai.run(id, task, (e) => {
          if (e.event.kind === "delta" && e.event.delta.kind === "text") {
            streamed += e.event.delta.text;
            target.message.set(streamed);
          }
        });
        target.message.set(result.text);
        this.#restore = { original, text: result.text, set: target.message.set };
      } catch (e) {
        target.message.set(original);
        const m = messageOf(e);
        if (m !== "cancelled" && !this.#stopped) this.notice = { kind: "error", text: m, anchor };
      }
    } finally {
      this.#done();
    }
  }

  /** "Explain": the answer streams into the inspector tab (or a dialog without one). */
  async explainTask(task: AiTask, title: string, anchor: Anchor = this.anchorHere()): Promise<void> {
    if (this.busy) return;
    this.phase = "asking";
    this.task = "explain";
    this.#stopped = false;
    try {
      if (!(await this.#ask(task, title, anchor))) return;
      this.phase = "running";
      this.explain = { status: "running", title, text: "", message: "" };
      this.#reveal();
      let streamed = "";
      const id = (this.#callId = nextCallId());
      try {
        const result = await this.app.backend.ai.run(id, task, (e) => {
          if (e.event.kind === "delta" && e.event.delta.kind === "text") {
            streamed += e.event.delta.text;
            this.explain = { ...this.explain, text: streamed };
          }
        });
        this.explain = { status: "done", title, text: result.text, message: "" };
      } catch (e) {
        const m = messageOf(e);
        this.explain =
          m === "cancelled" || this.#stopped
            ? { status: "done", title, text: streamed, message: "Stopped." }
            : { status: "error", title, text: streamed, message: m };
      }
    } finally {
      this.#done();
    }
  }

  stop(): void {
    this.#stopped = true;
    if (this.#callId) void this.app.backend.ai.cancel(this.#callId);
  }

  /** Puts the old message back after a suggestion, if the field still holds what the AI wrote. */
  undoSuggestion(current: string): boolean {
    const r = this.#restore;
    if (!r || current !== r.text) return false;
    r.set(r.original);
    this.#restore = null;
    return true;
  }

  // ---- setup ----

  /** "AI: Set up with your own key…" */
  setup(): void {
    this.notice = null;
    this.setupOpen = true;
  }

  closeSetup(): void {
    this.setupOpen = false;
    void this.refresh();
  }

  async turnOnForDevice(): Promise<void> {
    this.notice = null;
    try {
      await this.app.backend.ai.setDeviceOptOut(false);
    } catch (e) {
      this.notice = { kind: "error", text: messageOf(e), anchor: null };
    }
    await this.refresh();
  }

  dismissNotice(): void {
    this.notice = null;
  }

  /** Opens the Explain surface once more for the last answer (or the tab, when it is empty). */
  reveal(): void {
    this.#reveal();
  }

  // ---- internals ----

  /** The gate and the consent. `true`: the user pressed Send, and the core has the confirmation. */
  async #ask(task: AiTask, title: string, anchor: Anchor): Promise<boolean> {
    const ai = this.app.backend.ai;
    this.notice = null;
    try {
      const settings = await ai.settings();
      if (!settings || settings.profiles.length === 0) {
        this.configured = false;
        this.notice = { kind: "setup", text: "AI is off until you set up a provider with your own key or a local model. Nothing is sent without your OK.", anchor };
        return false;
      }
      const policy = await ai.policy();
      if (policy.file_off || policy.device_off) {
        this.configured = false;
        this.notice = policy.file_off
          ? { kind: "off", text: "The team turned AI off for this repository in .repotailor.yml.", anchor }
          : { kind: "device-off", text: "AI is turned off for this repository on this device.", anchor };
        return false;
      }
      const preview = await ai.preview(task);
      for (;;) {
        const decision = await new Promise<"send" | "cancel" | "show">((settle) => {
          this.consent = { preview, title, anchor, settle };
        });
        this.consent = null;
        if (decision === "cancel") return false;
        if (decision === "show") {
          const shown = (await this.app.showDialog({ title: "What is sent", width: 720, component: PreviewDialog, props: { preview, noRemember: true } })) as
            | { send?: boolean }
            | undefined;
          if (shown?.send !== true) return false;
        }
        break;
      }
      if (preview.required) await ai.confirmPreview(preview.profile);
      return true;
    } catch (e) {
      this.consent = null;
      this.notice = { kind: "error", text: messageOf(e), anchor };
      return false;
    }
  }

  #done(): void {
    this.phase = "idle";
    this.task = null;
    this.#callId = null;
    this.consent = null;
  }

  #reveal(): void {
    if (typeof window === "undefined") return;
    const claimed = !window.dispatchEvent(new CustomEvent(REVEAL_EVENT, { cancelable: true, detail: { tab: "explain" } }));
    if (claimed) return;
    // No inspector in this window: the same panel in a dialog.
    void this.app.showDialog({ title: "Explain", width: 720, component: ExplainDialog, props: { ai: this } });
  }

  #key(e: KeyboardEvent): void {
    const t = e.target as HTMLElement | null;
    if (e.key === "Escape") {
      if (this.notice) {
        this.notice = null;
        return;
      }
      if (this.phase === "running" && this.task === "suggest") {
        e.preventDefault();
        e.stopPropagation();
        this.stop();
        return;
      }
      if (t && "value" in t && this.undoSuggestion((t as HTMLTextAreaElement).value)) {
        e.preventDefault();
        e.stopPropagation();
      }
      return;
    }
    const mac = /Mac/.test(typeof navigator !== "undefined" ? navigator.platform : "");
    // The two keys of this strand also work when nothing dispatches `regions.shortcut` (a second
    // press of the same event is ignored: the first one made the controller busy).
    const message = shortcut("ai-message");
    const explain = shortcut("ai-explain");
    if (message && matchShortcut(e, mac, message) && this.target) {
      e.preventDefault();
      void this.suggest();
      return;
    }
    if (explain && matchShortcut(e, mac, explain) && this.onExplainKey) {
      e.preventDefault();
      this.onExplainKey();
      return;
    }
    const mod = mac ? e.metaKey : e.ctrlKey;
    if (mod && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "z" && t && "value" in t) {
      if (this.undoSuggestion((t as HTMLTextAreaElement).value)) {
        e.preventDefault();
        e.stopPropagation();
      }
    }
  }
}

const controllers = new WeakMap<object, AiInline>();

/** The one controller of a window. */
export function aiInline(app: AiHostApp): AiInline {
  let c = controllers.get(app);
  if (!c) {
    c = new AiInline(app);
    controllers.set(app, c);
  }
  return c;
}

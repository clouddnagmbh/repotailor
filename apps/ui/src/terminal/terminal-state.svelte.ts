// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The built-in terminal for the views (wave 7, strand A): the settings (off by default), the
// sessions of every open repository and the output the panes show. One store per app, shared by
// the bottom panel, the status bar entry and the settings page. The terminal is the user's own
// shell; when a command in it moved `.git`, the core says so (`changed`) and the app reloads, so
// the command line and the app agree.

import { BackendError, type Backend } from "../commands/backend";
import type { TerminalEvent, TerminalSession, TerminalSettings as WireSettings } from "../commands/types";
import type { AppState } from "../state/app.svelte";

/** Where an older version kept the choices: this window's `localStorage`. Read once to bring them
 *  over into `<config>/settings.json`, then removed. */
export const LEGACY_KEY = "repotailor.terminal";
export const DEFAULT_FONT_SIZE = 13;
export const MIN_FONT_SIZE = 9;
export const MAX_FONT_SIZE = 28;

export interface TerminalSettings {
  /** Off by default: nothing is rendered and the shortcut does nothing. */
  enabled: boolean;
  /** The program to run instead of `$SHELL` (empty = the user's shell). */
  shell: string;
  fontSize: number;
}

const defaults = (): TerminalSettings => ({ enabled: false, shell: "", fontSize: DEFAULT_FONT_SIZE });

export function clampFont(n: unknown): number {
  const v = typeof n === "number" && Number.isFinite(n) ? Math.round(n) : DEFAULT_FONT_SIZE;
  return Math.min(MAX_FONT_SIZE, Math.max(MIN_FONT_SIZE, v));
}

/** What an older version stored in the window, or `null`. */
export function readLegacySettings(): TerminalSettings | null {
  try {
    const raw = JSON.parse(localStorage.getItem(LEGACY_KEY) ?? "null") as Partial<TerminalSettings> | null;
    if (!raw || typeof raw !== "object") return null;
    return {
      enabled: raw.enabled === true,
      shell: typeof raw.shell === "string" ? raw.shell : "",
      fontSize: clampFont(raw.fontSize),
    };
  } catch {
    return null;
  }
}

function forgetLegacy(): void {
  try {
    localStorage.removeItem(LEGACY_KEY);
  } catch {
    // Nothing to remove without storage.
  }
}

const fromWire = (w: WireSettings): TerminalSettings => ({ enabled: w.enabled, shell: w.shell, fontSize: clampFont(w.font_size) });

/** The settings of the app: kept in `<config>/settings.json` through the backend (like the other
 *  settings pages), read by [`loadTerminalSettings`] when the shell starts. */
export const terminalSettings: TerminalSettings = $state(defaults());
/** Why the last read or write of the settings failed (a damaged file); `null` when it worked. */
export const terminalSettingsStatus = $state<{ error: string | null }>({ error: null });

let bound: Backend | null = null;
let touched = false;
const loading = new WeakMap<Backend, Promise<void>>();

/** Reads the stored settings once per backend. Nothing stored yet: the choices an older version
 *  kept in this window are taken over, stored, and the old key is removed. */
export function loadTerminalSettings(backend: Backend, legacy: () => TerminalSettings | null = readLegacySettings): Promise<void> {
  bound = backend;
  let p = loading.get(backend);
  if (!p) {
    p = (async () => {
      try {
        const stored = await backend.terminal.settings();
        if (stored) {
          if (!touched) Object.assign(terminalSettings, fromWire(stored));
        } else {
          const old = legacy();
          if (old) {
            if (!touched) Object.assign(terminalSettings, old);
            await persist(backend);
            forgetLegacy();
          }
        }
        terminalSettingsStatus.error = null;
      } catch (e) {
        terminalSettingsStatus.error = BackendError.from(e).message;
      }
    })();
    loading.set(backend, p);
  }
  return p;
}

async function persist(backend: Backend): Promise<void> {
  const s = $state.snapshot(terminalSettings);
  const stored = await backend.terminal.setSettings({ enabled: s.enabled, shell: s.shell, font_size: s.fontSize });
  Object.assign(terminalSettings, fromWire(stored));
}

/** Applies a choice at once and stores it in the config folder. */
export function saveTerminalSettings(patch: Partial<TerminalSettings>): void {
  touched = true;
  Object.assign(terminalSettings, patch, patch.fontSize === undefined ? {} : { fontSize: clampFont(patch.fontSize) });
  const backend = bound;
  if (!backend) return;
  persist(backend).then(
    () => (terminalSettingsStatus.error = null),
    (e) => (terminalSettingsStatus.error = BackendError.from(e).message),
  );
}

/** Test seam: forgets the bound backend and the defaults, as at a fresh start. */
export function resetTerminalSettings(): void {
  bound = null;
  touched = false;
  Object.assign(terminalSettings, defaults());
  terminalSettingsStatus.error = null;
}

export function toBase64(text: string): string {
  const bytes = new TextEncoder().encode(text);
  let s = "";
  for (const b of bytes) s += String.fromCharCode(b);
  return btoa(s);
}

export function fromBase64(data: string): Uint8Array {
  const s = atob(data);
  const out = new Uint8Array(s.length);
  for (let i = 0; i < s.length; i++) out[i] = s.charCodeAt(i);
  return out;
}

type Sink = (bytes: Uint8Array) => void;

export class TerminalStore {
  /** Every session of every open repository, oldest first. */
  sessions = $state<TerminalSession[]>([]);
  /** The panel is open. */
  open = $state(false);
  /** The session shown, per working tree. */
  chosen = $state<Record<string, string>>({});
  error = $state<string | null>(null);

  #sinks = new Map<string, Sink>();
  /** Output that came before its pane was there. */
  #pending = new Map<string, Uint8Array[]>();
  #stop: (() => void) | null = null;
  #started = false;

  constructor(readonly app: AppState) {}

  get enabled(): boolean {
    return terminalSettings.enabled;
  }

  /** Sessions of the active repository. */
  get mine(): TerminalSession[] {
    const id = this.app.activeTab?.id;
    return this.sessions.filter((s) => s.worktree === id);
  }

  get current(): TerminalSession | null {
    const id = this.app.activeTab?.id;
    if (!id) return null;
    const mine = this.mine;
    return mine.find((s) => s.id === this.chosen[id]) ?? mine[mine.length - 1] ?? null;
  }

  /** Starts listening and adopts sessions that already run (after the window reloaded). */
  async start(): Promise<void> {
    if (this.#started) return;
    this.#started = true;
    this.#stop = this.app.backend.terminal.onEvent((e) => this.#event(e));
    try {
      this.sessions = await this.app.backend.terminal.list();
    } catch (e) {
      this.error = BackendError.from(e).message;
    }
  }

  stop(): void {
    this.#stop?.();
    this.#stop = null;
    this.#started = false;
  }

  /** Opens or closes the panel; opening starts a first shell when the repository has none. */
  async toggle(): Promise<void> {
    if (!this.enabled) return;
    await this.start();
    this.open = !this.open;
    if (this.open && this.app.activeTab && this.mine.length === 0) await this.create();
  }

  async create(): Promise<void> {
    const tab = this.app.activeTab;
    if (!tab || !this.enabled) return;
    try {
      const shell = terminalSettings.shell.trim() || undefined;
      const s = await this.app.backend.terminal.spawn({ rows: 24, cols: 80 }, shell);
      this.sessions = [...this.sessions, s];
      this.chosen[tab.id] = s.id;
      this.open = true;
      this.error = null;
    } catch (e) {
      this.error = BackendError.from(e).message;
    }
  }

  choose(id: string): void {
    const s = this.sessions.find((x) => x.id === id);
    if (s) this.chosen[s.worktree] = id;
  }

  async close(id: string): Promise<void> {
    this.sessions = this.sessions.filter((s) => s.id !== id);
    this.#sinks.delete(id);
    this.#pending.delete(id);
    try {
      await this.app.backend.terminal.close(id);
    } catch {
      // Already gone.
    }
    if (this.mine.length === 0) this.open = false;
  }

  /** Sessions of repositories that are no longer open end with their tab. */
  async closeOrphans(): Promise<void> {
    const open = new Set(this.app.set.tabs.map((t) => t.id));
    for (const s of this.sessions.filter((x) => !open.has(x.worktree))) await this.close(s.id);
  }

  /** The pane of `id` takes the output; what came before is handed over at once. */
  attach(id: string, sink: Sink): () => void {
    this.#sinks.set(id, sink);
    for (const chunk of this.#pending.get(id) ?? []) sink(chunk);
    this.#pending.delete(id);
    return () => {
      if (this.#sinks.get(id) === sink) this.#sinks.delete(id);
    };
  }

  write = (id: string, text: string): void => {
    void this.app.backend.terminal.write(id, toBase64(text)).catch(() => {});
  };

  resize = (id: string, rows: number, cols: number): void => {
    void this.app.backend.terminal.resize(id, { rows, cols }).catch(() => {});
  };

  #event(e: TerminalEvent): void {
    if (e.kind === "output") {
      const bytes = fromBase64(e.data);
      const sink = this.#sinks.get(e.session);
      if (sink) sink(bytes);
      else this.#pending.set(e.session, [...(this.#pending.get(e.session) ?? []), bytes]);
    } else if (e.kind === "exit") {
      this.sessions = this.sessions.map((s) => (s.id === e.session ? { ...s, exited: e.code } : s));
    } else {
      // The shell changed `.git` (a commit, a checkout …): the views read again.
      void this.app.reload();
    }
  }
}

const stores = new WeakMap<AppState, TerminalStore>();

/** The one store of `app`. */
export function terminalStore(app: AppState): TerminalStore {
  let s = stores.get(app);
  if (!s) {
    s = new TerminalStore(app);
    stores.set(app, s);
  }
  return s;
}

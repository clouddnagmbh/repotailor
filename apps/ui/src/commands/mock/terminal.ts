// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Mock of `TerminalApi` (wave 7, strand A): a scripted shell for the browser harness and
// Playwright. It echoes what is typed, answers a few commands (`echo`, `pwd`, `ls`, `exit`,
// `git commit …`, which also reports a `changed` event like the core does) and has no
// relation to a real shell.

import { BackendError, type TerminalApi } from "../backend";
import type { TerminalEvent, TerminalSession, TerminalSettings, TerminalSize } from "../types";

const PROMPT = "$ ";

export class MockTerminal implements TerminalApi {
  #sessions: TerminalSession[] = [];
  #handlers = new Set<(event: TerminalEvent) => void>();
  #lines = new Map<string, string>();
  #seq = 0;
  #settings: TerminalSettings | null = null;

  constructor(private readonly worktree: () => string | null = () => "/demo/app") {}

  async settings(): Promise<TerminalSettings | null> {
    return this.#settings && { ...this.#settings };
  }

  async setSettings(settings: TerminalSettings): Promise<TerminalSettings> {
    // The same rules as `rpt_app::workspace::TerminalSettings::save`.
    this.#settings = {
      enabled: settings.enabled,
      shell: settings.shell.trim(),
      font_size: Math.min(28, Math.max(9, Math.round(settings.font_size))),
    };
    return { ...this.#settings };
  }

  async spawn(size: TerminalSize, shell?: string): Promise<TerminalSession> {
    const worktree = this.worktree();
    if (!worktree) throw new BackendError("not-found", "no repository is open");
    const session: TerminalSession = {
      id: `term-${++this.#seq}`,
      worktree,
      shell: shell ?? "/bin/zsh",
      size,
      started: Math.floor(Date.now() / 1000),
    };
    this.#sessions.push(session);
    this.#lines.set(session.id, "");
    setTimeout(() => this.#print(session.id, `Mock terminal in ${worktree}\r\n${PROMPT}`), 0);
    return { ...session };
  }

  async list(worktree?: string): Promise<TerminalSession[]> {
    return this.#sessions.filter((s) => !worktree || s.worktree === worktree).map((s) => ({ ...s }));
  }

  async write(session: string, data: string): Promise<void> {
    if (!this.#lines.has(session)) throw new BackendError("not-found", `terminal session ${session}`);
    const text = new TextDecoder().decode(Uint8Array.from(atob(data), (c) => c.charCodeAt(0)));
    for (const ch of text) {
      if (ch === "\r" || ch === "\n") {
        const line = this.#lines.get(session) ?? "";
        this.#lines.set(session, "");
        this.#run(session, line.trim());
      } else if (ch === "\x7f") {
        const line = this.#lines.get(session) ?? "";
        if (line) {
          this.#lines.set(session, line.slice(0, -1));
          this.#print(session, "\b \b");
        }
      } else if (ch >= " ") {
        this.#lines.set(session, (this.#lines.get(session) ?? "") + ch);
        this.#print(session, ch);
      }
    }
  }

  async resize(session: string, size: TerminalSize): Promise<void> {
    const s = this.#sessions.find((x) => x.id === session);
    if (!s) throw new BackendError("not-found", `terminal session ${session}`);
    s.size = size;
  }

  async close(session: string): Promise<void> {
    if (!this.#lines.has(session)) throw new BackendError("not-found", `terminal session ${session}`);
    this.#sessions = this.#sessions.filter((s) => s.id !== session);
    this.#lines.delete(session);
  }

  onEvent(handler: (event: TerminalEvent) => void): () => void {
    this.#handlers.add(handler);
    return () => this.#handlers.delete(handler);
  }

  #emit(event: TerminalEvent): void {
    setTimeout(() => this.#handlers.forEach((h) => h(event)), 0);
  }

  #print(session: string, text: string): void {
    this.#emit({ kind: "output", session, data: btoa(unescape(encodeURIComponent(text))) });
  }

  #run(session: string, line: string): void {
    const s = this.#sessions.find((x) => x.id === session);
    if (!s) return;
    let out = "";
    if (line.startsWith("echo ")) out = line.slice(5).replace(/\$REPOTAILOR/g, "1");
    else if (line === "pwd") out = s.worktree;
    else if (line === "ls") out = "README.md  src";
    else if (line.startsWith("git commit")) {
      out = "[main 1a2b3c4] committed in the mock terminal";
      this.#emit({ kind: "changed", session });
    } else if (line === "exit") {
      s.exited = 0;
      this.#print(session, "\r\n");
      this.#emit({ kind: "exit", session, code: 0 });
      return;
    } else if (line !== "") out = `mock: ${line.split(" ")[0]}: command not found`;
    this.#print(session, `\r\n${out ? out + "\r\n" : ""}${PROMPT}`);
  }
}

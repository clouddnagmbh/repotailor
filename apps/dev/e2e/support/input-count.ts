// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 8 (interface): the counter of real inputs behind the click table of
// docs/wellen/welle-8.md, section 12. A task is "N actions": one mouse press (any button, so a
// right click is one) or one key chord outside typing. Typing text (names, messages, search
// terms) is never counted. What counts is decided in the page, on the trusted events the
// browser really delivers (`isTrusted`), so a script that dispatches synthetic events cannot
// make a task look cheaper.
//
//   const inputs = await trackInputs(page);       // before `page.goto`
//   await page.goto("/?open=1");
//   await inputs.reset();                          // the task starts here
//   await page.keyboard.press("Meta+b");
//   await page.keyboard.type("feat");              // typing: not counted
//   await page.keyboard.press("Enter");
//   await inputs.expectAtMost(TARGETS["T-09"]);    // 2 keys
//
// Counting rules:
// - `pointerdown` counts as a click (left, middle, right, back/forward buttons); a drag is one
//   press, its moves and the release are not counted.
// - `keydown` counts as a key unless it is a modifier alone, an auto-repeat, or, inside a text
//   field (`input`, `textarea`, contenteditable), a plain printable character, Backspace or
//   Delete. Enter, Escape, Tab, arrows and every chord with ⌘, Ctrl or Alt count everywhere.

import { expect, type Page } from "@playwright/test";

export interface InputTotals {
  clicks: number;
  keys: number;
  /** `clicks + keys`. */
  actions: number;
}

/** The most a task may take; absent fields are not checked. */
export interface InputBudget {
  actions?: number;
  clicks?: number;
  keys?: number;
}

export interface InputCounter {
  read(): Promise<InputTotals>;
  /** Starts counting again from zero (the task begins here). */
  reset(): Promise<void>;
  /** Fails with the numbers if the task took more than `budget`. */
  expectAtMost(budget: InputBudget): Promise<InputTotals>;
}

interface CounterWindow {
  __rptInputs?: { clicks: number; keys: number };
}

/** Installs the counter in every page of `page` (call it before `goto`). */
export async function trackInputs(page: Page): Promise<InputCounter> {
  await page.addInitScript(() => {
    const w = window as unknown as CounterWindow;
    if (w.__rptInputs) return;
    const totals = { clicks: 0, keys: 0 };
    w.__rptInputs = totals;
    const MODIFIERS = new Set(["Shift", "Control", "Alt", "Meta", "AltGraph", "CapsLock", "Fn", "OS"]);
    const inField = (t: EventTarget | null) => {
      const el = t instanceof HTMLElement ? t : null;
      if (!el) return false;
      if (el.isContentEditable) return true;
      if (el instanceof HTMLTextAreaElement) return true;
      return el instanceof HTMLInputElement && !["checkbox", "radio", "button", "submit", "range"].includes(el.type);
    };
    document.addEventListener(
      "pointerdown",
      (e) => {
        if (e.isTrusted) totals.clicks++;
      },
      true,
    );
    document.addEventListener(
      "keydown",
      (e) => {
        if (!e.isTrusted || e.repeat || MODIFIERS.has(e.key)) return;
        const chord = e.metaKey || e.ctrlKey || e.altKey;
        const typing = !chord && (e.key.length === 1 || e.key === "Backspace" || e.key === "Delete");
        if (inField(e.target) && typing) return;
        totals.keys++;
      },
      true,
    );
  });

  const read = async (): Promise<InputTotals> => {
    const t = await page.evaluate(() => (window as unknown as CounterWindow).__rptInputs ?? { clicks: 0, keys: 0 });
    return { clicks: t.clicks, keys: t.keys, actions: t.clicks + t.keys };
  };
  return {
    read,
    reset: async () => {
      await page.evaluate(() => {
        const t = (window as unknown as CounterWindow).__rptInputs;
        if (t) {
          t.clicks = 0;
          t.keys = 0;
        }
      });
    },
    expectAtMost: async (budget) => {
      const got = await read();
      if (budget.actions !== undefined) expect(got.actions, `actions (${got.clicks} clicks, ${got.keys} keys)`).toBeLessThanOrEqual(budget.actions);
      if (budget.clicks !== undefined) expect(got.clicks, "clicks").toBeLessThanOrEqual(budget.clicks);
      if (budget.keys !== undefined) expect(got.keys, "keys").toBeLessThanOrEqual(budget.keys);
      return got;
    },
  };
}

/** The targets of the table in section 12 ("Ziel"), as the most actions each task may take.
 *  Tasks that depend on a number the user chooses (T-06: n lines) have no entry. */
export const TARGETS: Readonly<Record<string, InputBudget>> = {
  "T-01": { actions: 1 },
  "T-02": { actions: 2 },
  "T-03": { actions: 2 },
  "T-04": { actions: 1 },
  "T-05": { keys: 2 },
  "T-07": { actions: 2 },
  "T-08": { actions: 2 },
  "T-09": { keys: 2, clicks: 0 },
  "T-10": { keys: 2, clicks: 0 },
  "T-11": { keys: 2, clicks: 0 },
  "T-12": { keys: 2, clicks: 0 },
  "T-13": { actions: 1 },
  "T-14": { actions: 1 },
  "T-15": { actions: 1 },
  "T-16": { actions: 2 },
  "T-17": { actions: 2 },
  "T-18": { actions: 3 },
  "T-19": { actions: 3 },
  "T-20": { actions: 2 },
  "T-21": { actions: 4 },
  "T-22": { actions: 2 },
  "T-23": { keys: 2, clicks: 0 },
  "T-24": { actions: 3 },
  "T-25": { actions: 2 },
  "T-26": { actions: 3 },
  "T-27": { actions: 1 },
  "T-28": { actions: 1 },
  "T-29": { actions: 1 },
  "T-30": { actions: 1 },
  "T-31": { actions: 3 },
  "T-32": { actions: 2 },
  "T-33": { actions: 1 },
  "T-34": { actions: 1 },
  "T-35": { keys: 2, clicks: 0 },
};

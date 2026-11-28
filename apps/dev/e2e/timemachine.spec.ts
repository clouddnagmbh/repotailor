// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 2, gate points A-7 and A-8 on the mock: the time machine's settings (on/off, interval of
// at least one minute with 5 as the default, retention, size limit) and the timeline with its
// time axis, the preview of a point (refs, commits, files, diff), restoring it as an operation of
// its own, and the question after an interrupted operation.

import { expect, test } from "@playwright/test";

const timeline = '[data-testid="git-extension-view"][data-view="timemachine/timeline"]';

test("A-8 timeline with its time axis: preview of a point, restore", async ({ page }) => {
  await page.goto("/?open=1");
  await page.getByRole("button", { name: "More repository actions" }).click();
  await page.getByRole("menuitem", { name: /^Time machine/ }).click();
  const view = page.locator(timeline);
  await expect(view).toBeVisible();

  // Operations and snapshots in one sequence, newest first.
  const list = view.getByRole("list", { name: "Timeline" });
  const entries = list.getByRole("button");
  await expect(entries.first()).toContainText("Commit 2 files");
  await expect(list.locator('[data-kind="snapshot"]')).toHaveCount(3);
  await expect(list.locator('[data-kind="operation"]')).toHaveCount(1);

  // The time axis (wave 8) walks the same sequence: Home goes to the oldest point, Enter picks it.
  await expect(view.getByTestId("time-mark")).toHaveCount(4);
  await view.getByTestId("time-axis").focus();
  await page.keyboard.press("Home");
  await page.keyboard.press("Enter");
  await expect(entries.nth(3)).toHaveAttribute("aria-current", "true");
  await expect(view.getByRole("heading", { name: "Restore the snapshot" })).toBeVisible();

  // The preview names the ref that moves, the commits and the files; a file shows its diff.
  await expect(view.getByRole("list", { name: "Ref moves" })).toContainText("main");
  await expect(view.getByRole("list", { name: "Commits afterwards" })).toContainText("Initial commit");
  await view.getByRole("list", { name: "Files" }).getByRole("button", { name: /README\.md/ }).click();
  const diff = view.getByTestId("point-diff");
  await expect(diff).toContainText("-A small project, described.");
  await expect(diff).toContainText("+A small project.");

  // An operation offers the state before and after it.
  await entries.first().click();
  await view.getByRole("radio", { name: "Before it" }).check();
  await expect(view.getByRole("heading", { name: "Restore the state before" })).toBeVisible();

  // Restoring is an operation of its own and lands at the top of the timeline.
  await view.getByRole("button", { name: "Restore this point" }).click();
  await expect(view.getByRole("status")).toContainText("Restore the state before");
  await expect(entries.first()).toContainText("Restore the state before");

  // A snapshot by hand.
  await view.getByRole("button", { name: "Take a snapshot" }).click();
  await expect(view.getByRole("status")).toHaveText("Snapshot taken.");
  await expect(entries.first()).toContainText("Snapshot by hand");
});

test("A-8 after an interrupted operation the timeline asks: back or keep", async ({ page }) => {
  await page.goto("/?open=1&recovery=1");
  // It opens by itself and asks.
  const view = page.locator(timeline);
  await expect(view).toBeVisible();
  const question = view.getByTestId("recovery");
  await expect(question).toContainText("Switch to feature/login");
  await question.getByRole("button", { name: "Go back to before" }).click();
  await expect(question).toHaveCount(0);
  await expect(view.getByRole("status")).toContainText("Back to the state before: Switch to feature/login");
  const entries = view.getByRole("list", { name: "Timeline" }).getByRole("button");
  await expect(entries.nth(0)).toContainText("Back to the state before");
  await expect(view.getByRole("list", { name: "Timeline" })).toContainText("interrupted: Switch to feature/login");
});

test("A-8 the graph shows the question too, and keep logs it as interrupted", async ({ page }) => {
  await page.goto("/?open=1&recovery=1");
  await expect(page.locator(timeline)).toBeVisible();
  await page.getByTestId("place-history").click();
  // The shell shows one hint at a time: earlier ones (the profile's) are dismissed first.
  const hint = page.locator('[data-testid="extension-git-hint"][data-view="graph"]');
  for (let i = 0; i < 5; i++) {
    await expect(hint).toBeVisible();
    if ((await hint.textContent())?.includes("was interrupted")) break;
    await hint.getByRole("button", { name: "Dismiss hint" }).click();
  }
  await expect(hint).toContainText('"Switch to feature/login" was interrupted.');
  await hint.getByRole("button", { name: "Keep as it is" }).click();
  await expect(page.getByText(/was interrupted\. Go back/)).toHaveCount(0);
});

test("A-7 time machine settings: interval, retention, size limit, on/off", async ({ page }) => {
  await page.goto("/?open=1#settings/timemachine");
  const settings = page.getByTestId("settings-page-timemachine");
  await expect(settings).toBeVisible();
  const on = settings.getByRole("checkbox", { name: "Take snapshots while I work" });
  const every = settings.getByRole("spinbutton", { name: "Every (minutes)" });
  await expect(on).toBeChecked();
  await expect(every).toHaveValue("5");
  await expect(every).toHaveAttribute("min", "1");

  await every.fill("0");
  await every.press("Enter");
  await every.blur();
  await expect(settings.getByRole("status")).toHaveText("Saved");
  await expect(every).toHaveValue("1"); // at least one minute

  const keep = settings.getByRole("spinbutton", { name: "Keep points for (days)" });
  await keep.fill("30");
  await keep.blur();
  await expect(keep).toHaveValue("30");
  const size = settings.getByRole("spinbutton", { name: "Skip files larger than (MB)" });
  await size.fill("2");
  await size.blur();
  await expect(size).toHaveValue("2");

  // Off stops the timer only; the interval cannot be edited then.
  await on.uncheck();
  await expect(on).not.toBeChecked();
  await expect(every).toBeDisabled();
  await on.check();
  await expect(every).toBeEnabled();
});

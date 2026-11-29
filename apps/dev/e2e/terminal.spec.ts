// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 7, gate point A-3: the built-in terminal on the mock's scripted shell. Off by default:
// nothing is rendered and Ctrl+` does nothing. Switched on in the settings: the entry in the
// status bar, the panel with a tab per session, the shortcut, typing and output.
// (The real PTY is proven in `cargo test -p rpt-terminal` and `cargo test -p rpt-desktop --test terminal`.)

import { expect, test, type Page } from "@playwright/test";

async function switchOn(page: Page) {
  await page.getByRole("button", { name: "Settings" }).click();
  await page.getByRole("navigation", { name: "Settings pages" }).getByRole("button", { name: "Terminal" }).click();
  const on = page.getByRole("checkbox", { name: "Built-in terminal" });
  await expect(on).not.toBeChecked();
  await on.check();
  await page.getByRole("button", { name: "Done" }).click();
}

test("A-3 off: nothing is rendered and Ctrl+` does nothing", async ({ page }) => {
  await page.goto("/?open=1");
  await expect(page.getByTestId("repository-view")).toBeVisible();
  await expect(page.getByTestId("terminal-status")).toHaveCount(0);
  await expect(page.getByTestId("terminal-panel")).toHaveCount(0);
  await page.keyboard.press("Control+`");
  await expect(page.getByTestId("terminal-panel")).toHaveCount(0);
  await expect(page.getByTestId("terminal-pane")).toHaveCount(0);
});

test("A-3 on: status bar entry, Ctrl+` panel, sessions, typing and output", async ({ page }) => {
  await page.goto("/?open=1");
  await switchOn(page);

  const status = page.getByTestId("terminal-status");
  await expect(status).toBeVisible();
  const panel = page.getByTestId("terminal-panel");
  await expect(panel).toBeHidden();

  // The shortcut opens the panel with a first shell.
  await page.keyboard.press("Control+`");
  await expect(panel).toBeVisible();
  await expect(page.getByTestId("terminal-tab")).toHaveCount(1);
  const screen = page.locator('[data-testid="terminal-pane"]:visible .xterm-rows');
  await expect(screen).toContainText("Mock terminal in");

  // Typing reaches the shell and its answer is drawn.
  await page.locator('[data-testid="terminal-pane"]:visible .xterm-helper-textarea').focus();
  await page.keyboard.type("echo hello $REPOTAILOR");
  await page.keyboard.press("Enter");
  await expect(screen).toContainText("hello 1");

  // A second session, switching between them.
  await page.getByTestId("terminal-new").click();
  await expect(page.getByTestId("terminal-tab")).toHaveCount(2);
  await expect(page.locator('[data-testid="terminal-pane"]:visible .xterm-rows')).not.toContainText("hello 1");
  await page.getByTestId("terminal-tab").first().click();
  await expect(page.locator('[data-testid="terminal-pane"]:visible .xterm-rows')).toContainText("hello 1");

  // The shortcut hides it again, the status bar entry shows it, closing the last session closes the panel.
  await page.keyboard.press("Control+`");
  await expect(panel).toBeHidden();
  await status.click();
  await expect(panel).toBeVisible();
  await page.getByTestId("terminal-close").first().click();
  await page.getByTestId("terminal-close").first().click();
  await expect(panel).toBeHidden();
  await expect(status).toBeVisible();
});

test("A-3 switching it off removes everything", async ({ page }) => {
  await page.goto("/?open=1");
  await switchOn(page);
  await expect(page.getByTestId("terminal-status")).toBeVisible();
  await page.getByRole("button", { name: "Settings" }).click();
  await page.getByRole("navigation", { name: "Settings pages" }).getByRole("button", { name: "Terminal" }).click();
  await page.getByRole("checkbox", { name: "Built-in terminal" }).uncheck();
  await page.getByRole("button", { name: "Done" }).click();
  await expect(page.getByTestId("terminal-status")).toHaveCount(0);
  await page.keyboard.press("Control+`");
  await expect(page.getByTestId("terminal-panel")).toHaveCount(0);
});

test("the choices an older version kept in the window are taken over once", async ({ page }) => {
  await page.addInitScript(() => {
    if (!sessionStorage.getItem("seeded")) {
      localStorage.setItem("repotailor.terminal", JSON.stringify({ enabled: true, shell: "", fontSize: 18 }));
      sessionStorage.setItem("seeded", "1");
    }
  });
  await page.goto("/?open=1");
  await expect(page.getByTestId("terminal-status")).toBeVisible();
  await expect.poll(() => page.evaluate(() => localStorage.getItem("repotailor.terminal"))).toBeNull();
  await page.getByRole("button", { name: "Settings" }).click();
  await page.getByRole("navigation", { name: "Settings pages" }).getByRole("button", { name: "Terminal" }).click();
  await expect(page.getByRole("checkbox", { name: "Built-in terminal" })).toBeChecked();
  await expect(page.getByRole("spinbutton", { name: "Font size" })).toHaveValue("18");
});

test("search in the terminal: count, next and previous, Esc returns the focus, Ctrl+F stays with the shell", async ({ page }) => {
  await page.goto("/?open=1");
  await switchOn(page);
  await page.keyboard.press("Control+`");
  const screen = page.locator('[data-testid="terminal-pane"]:visible .xterm-rows');
  await expect(screen).toContainText("Mock terminal in");
  const helper = page.locator('[data-testid="terminal-pane"]:visible .xterm-helper-textarea');
  await helper.focus();
  for (const line of ["echo needle one", "echo hay", "echo needle two"]) {
    await page.keyboard.type(line);
    await page.keyboard.press("Enter");
  }
  await expect(screen).toContainText("needle two");

  // Plain Ctrl+F is for the shell (readline): no search bar.
  await page.keyboard.press("Control+f");
  await expect(page.getByTestId("terminal-search")).toHaveCount(0);

  const mac = await page.evaluate(() => /Mac|iPhone|iPad/.test(navigator.platform));
  await page.keyboard.press(mac ? "Meta+f" : "Control+Shift+f");
  const bar = page.getByTestId("terminal-search");
  await expect(bar).toBeVisible();
  const input = page.getByTestId("terminal-search-input");
  await expect(input).toBeFocused();

  // Each echo shows "needle" twice (the typed command and its output): four matches.
  const count = page.getByTestId("terminal-search-count");
  await input.fill("needle");
  await expect(count).toHaveText(/\d of 4/);
  await input.press("Enter");
  const first = (await count.innerText()).trim();
  await input.press("Enter");
  const second = (await count.innerText()).trim();
  expect(second).not.toBe(first);
  await input.press("Shift+Enter");
  await expect(count).toHaveText(first);

  await input.fill("nothing-like-this");
  await expect(count).toHaveText("No results");

  // Case toggle and regex: an invalid expression is a note, not an error.
  await input.fill("NEEDLE");
  await expect(count).toHaveText(/of 4/);
  await page.getByTestId("terminal-search-case").click();
  await expect(count).toHaveText("No results");
  await page.getByTestId("terminal-search-case").click();
  await page.getByTestId("terminal-search-regex").click();
  await input.fill("needle (");
  await expect(count).toHaveText("Not a valid regular expression");
  await input.fill("nee+dle \\w+");
  await expect(count).toHaveText(/of 4/);

  // Esc closes the bar and the terminal has the focus again.
  await input.press("Escape");
  await expect(bar).toHaveCount(0);
  await expect(helper).toBeFocused();
});

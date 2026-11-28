// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 8, strand A: the window. Click targets T-01, T-02, T-18, T-28, T-29, T-32 and T-34 counted
// with `support/input-count.ts`, and the gate points W8-2 (zones), W8-5 (navigation), W8-10
// (design) and W8-11 (first start) on the mock backend.

import { expect, test, type Page } from "@playwright/test";

import { TARGETS, trackInputs } from "./support/input-count";

const sidebar = (page: Page) => page.getByRole("navigation", { name: "Repository" });
const tab = (page: Page, name: string | RegExp) => page.getByRole("tab", { name });

test.describe("click targets", () => {
  test("T-01 a repository opens in one action", async ({ page }) => {
    const inputs = await trackInputs(page);
    await page.goto("/?picks=/Users/dev/src/requesttailor");
    await expect(page.getByTestId("empty-state")).toBeVisible();
    await inputs.reset();
    await page.getByRole("button", { name: "Open repository" }).first().click();
    await expect(page.getByTestId("repository-view")).toBeVisible();
    await inputs.expectAtMost(TARGETS["T-01"]!);
  });

  test("T-02 the address on the clipboard clones in two actions", async ({ page, context }) => {
    await context.grantPermissions(["clipboard-read", "clipboard-write"]);
    const inputs = await trackInputs(page);
    await page.goto("/");
    await page.evaluate(() => navigator.clipboard.writeText("https://github.com/acme/orders.git"));
    await inputs.reset();
    await page.keyboard.press("ControlOrMeta+v");
    const dialog = page.getByRole("dialog", { name: "Clone repository" });
    await expect(dialog.getByLabel("Address")).toHaveValue("https://github.com/acme/orders.git");
    await dialog.getByRole("button", { name: "Clone", exact: true }).click();
    await expect(page.getByTestId("repository-view")).toHaveAccessibleName("orders");
    await inputs.expectAtMost(TARGETS["T-02"]!);
  });

  test("T-18 a pull request opens from the sidebar in three actions", async ({ page }) => {
    const inputs = await trackInputs(page);
    await page.goto("/?open=1&review=github&token=1");
    await expect(page.getByTestId("sidebar-pulls").getByTestId("sidebar-item")).toHaveCount(2);
    await inputs.reset();
    await page.getByTestId("sidebar-pulls").getByTestId("sidebar-item").first().getByRole("button").first().click();
    await expect(page.locator('[data-testid="git-view"][data-kind="review"]')).toBeVisible();
    await inputs.expectAtMost(TARGETS["T-18"]!);
  });

  test("T-28 the undo text names the action, one action takes it back", async ({ page }) => {
    const inputs = await trackInputs(page);
    await page.goto("/?open=1&identity=1");
    // The first operation the mock sees only starts its journal; the second one is named.
    await page.getByTestId("git-file-check").nth(1).uncheck();
    await page.getByTestId("git-file-check").nth(2).uncheck();
    await page.getByTestId("git-message").fill("First");
    await page.getByTestId("git-commit").click();
    await page.getByTestId("place-history").click();
    await expect(page.getByTestId("graph-row").first()).toContainText("First");
    await page.getByTestId("place-changes").click();
    await page.getByTestId("git-file-check").first().check();
    await page.getByTestId("git-message").fill("Name the action");
    await page.getByTestId("git-commit").click();
    await page.getByTestId("place-history").click();
    await expect(page.getByTestId("graph-row").first()).toContainText("Name the action");
    await expect(page.getByTestId("undo-hint-text")).toContainText(/Committed/);
    await inputs.reset();
    await page.getByTestId("undo-hint-undo").click();
    await expect(page.getByTestId("undo-hint-text")).toContainText("Undid");
    await inputs.expectAtMost(TARGETS["T-28"]!);
  });

  test("T-29 the clock opens the time machine in one action", async ({ page }) => {
    const inputs = await trackInputs(page);
    await page.goto("/?open=1");
    await expect(page.getByTestId("status-clock")).toContainText("Time machine");
    await inputs.reset();
    await page.getByTestId("status-clock").click();
    await expect(page.getByTestId("timeline")).toBeVisible();
    await inputs.expectAtMost(TARGETS["T-29"]!);
  });

  test("T-32 Ctrl+` asks once to turn the terminal on, Enter confirms", async ({ page }) => {
    const inputs = await trackInputs(page);
    await page.goto("/?open=1");
    await expect(page.getByTestId("terminal-panel")).toHaveCount(0);
    await inputs.reset();
    await page.keyboard.press("Control+`");
    await expect(page.getByTestId("terminal-ask")).toBeVisible();
    await page.keyboard.press("Enter");
    await expect(page.getByTestId("terminal-panel")).toBeVisible();
    await inputs.expectAtMost(TARGETS["T-32"]!);
  });

  test("T-34 back is one action: ⌘[ or mouse button 4", async ({ page }) => {
    const inputs = await trackInputs(page);
    await page.goto("/?open=1");
    await page.getByTestId("place-history").click();
    await expect(page.locator('[data-testid="git-view"][data-kind="graph"]')).toBeVisible();
    await page.getByTestId("place-files").click();
    await expect(page.locator('[data-testid="git-view"][data-kind="file"]')).toBeVisible();
    await inputs.reset();
    await page.keyboard.press("ControlOrMeta+[");
    await expect(page.locator('[data-testid="git-view"][data-kind="graph"]')).toBeVisible();
    await inputs.expectAtMost(TARGETS["T-34"]!);

    // The mouse button "back" (button 4) is one action as well.
    await page.getByTestId("place-files").click();
    await expect(page.locator('[data-testid="git-view"][data-kind="file"]')).toBeVisible();
    await inputs.reset();
    const cdp = await page.context().newCDPSession(page);
    const at = { x: 700, y: 400, button: "back" as const, buttons: 8, clickCount: 1 };
    await cdp.send("Input.dispatchMouseEvent", { type: "mousePressed", ...at });
    await cdp.send("Input.dispatchMouseEvent", { type: "mouseReleased", ...at });
    await expect(page.locator('[data-testid="git-view"][data-kind="graph"]')).toBeVisible();
    await inputs.expectAtMost(TARGETS["T-34"]!);
  });
});

test("W8-2 zones: the main area is never empty, the sidebar has no form, a diff opens in place", async ({ page }) => {
  await page.goto("/?open=1");
  // Dirty: Changes. A clean tree shows the history (the default view follows the state).
  await expect(page.getByTestId("default-view")).toBeVisible();
  await expect(page.getByTestId("default-view")).not.toBeEmpty();
  // The five zones.
  await expect(page.getByRole("toolbar", { name: /Repository|Context/ })).toBeVisible();
  await expect(sidebar(page)).toBeVisible();
  await expect(page.getByTestId("repository-view")).toBeVisible();
  await expect(page.getByTestId("inspector")).toHaveCount(0);
  await expect(page.locator("footer.status")).toBeVisible();
  // The sidebar holds references and places, not a commit form.
  await expect(sidebar(page).locator("textarea")).toHaveCount(0);
  await expect(sidebar(page).getByRole("button", { name: /^Commit/ })).toHaveCount(0);
  // ⌘\ and ⌘I.
  await page.keyboard.press("ControlOrMeta+\\");
  await expect(sidebar(page)).toHaveCount(0);
  await page.keyboard.press("ControlOrMeta+\\");
  await expect(sidebar(page)).toBeVisible();
  await page.keyboard.press("ControlOrMeta+i");
  await expect(page.getByTestId("inspector")).toBeVisible();
  await page.keyboard.press("ControlOrMeta+i");
  await expect(page.getByTestId("inspector")).toHaveCount(0);
  // Picking a branch fills the inspector (it opens by itself unless you closed it); no dialog opens.
  await page.evaluate(() => localStorage.clear());
  await page.reload();
  await sidebar(page).getByTestId("sidebar-item").filter({ hasText: "main" }).first().getByRole("button").first().click();
  await expect(page.getByTestId("inspector")).toBeVisible();
  await expect(page.getByRole("dialog")).toHaveCount(0);
});

test("W8-5 navigation: back and forward, also after a view closed; the repository is never changed", async ({ page }) => {
  await page.goto("/?open=1");
  const view = (kind: string) => page.locator(`[data-testid="git-view"][data-kind="${kind}"]`);
  await expect(page.getByTestId("nav-back")).toBeDisabled();
  await page.getByTestId("place-history").click();
  await page.getByTestId("place-files").click();
  await expect(view("file")).toBeVisible();
  await expect(page.getByTestId("nav-back")).toBeEnabled();
  await page.keyboard.press("ControlOrMeta+[");
  await expect(view("graph")).toBeVisible();
  await expect(page.getByTestId("nav-forward")).toBeEnabled();
  await page.keyboard.press("ControlOrMeta+]");
  await expect(view("file")).toBeVisible();
  // Closing a view is "back".
  await page.getByTestId("git-view-close").click();
  await expect(view("file")).toHaveCount(0);
  await page.getByTestId("nav-back").click();
  await expect(page.getByTestId("default-view")).toBeVisible();
  // Nothing of this changed the repository: no undo is offered.
  await expect(page.getByTestId("undo-hint")).toHaveCount(0);
});

test.describe("W8-10 design", () => {
  for (const scheme of ["light", "dark"] as const) {
    test(`the window in ${scheme}: screenshot, names, focus order, contrast`, async ({ page }, info) => {
      await page.emulateMedia({ colorScheme: scheme });
      await page.setViewportSize({ width: 1440, height: 900 });
      await page.goto("/?open=2&review=github&token=1");
      await sidebar(page).getByTestId("sidebar-item").filter({ hasText: "auth" }).first().getByRole("button").first().click();
      await expect(page.getByTestId("inspector")).toBeVisible();
      await info.attach(`window-${scheme}`, { body: await page.screenshot(), contentType: "image/png" });

      // Landmarks and names.
      await expect(page.getByRole("navigation", { name: "Repository" })).toBeVisible();
      await expect(page.getByRole("complementary", { name: "Inspector" })).toBeVisible();
      await expect(page.getByRole("main")).toBeVisible();
      for (const b of await page.getByRole("button").all()) {
        const name = (await b.getAttribute("aria-label")) ?? (await b.innerText()) ?? "";
        const title = (await b.getAttribute("title")) ?? "";
        expect((name + title).trim().length, "every button has a name").toBeGreaterThan(0);
      }

      // Focus order: tabs, then the context bar, then the sidebar, then the main area.
      await page.locator("body").click({ position: { x: 2, y: 2 } });
      const order: string[] = [];
      for (let i = 0; i < 40; i++) {
        await page.keyboard.press("Tab");
        order.push(
          await page.evaluate(() => {
            const el = document.activeElement as HTMLElement | null;
            const zone = el?.closest("[role=tablist],[role=toolbar],nav,main,aside,footer");
            return zone ? (zone.getAttribute("role") ?? zone.tagName.toLowerCase()) : "none";
          }),
        );
      }
      const first = (z: string) => order.indexOf(z);
      expect(first("tablist")).toBeGreaterThanOrEqual(0);
      expect(first("toolbar")).toBeGreaterThan(first("tablist"));
      expect(first("nav")).toBeGreaterThan(first("toolbar"));

      // Contrast of the text of a sidebar row against its background (WCAG AA, 4.5:1).
      const ratio = await page.evaluate(() => {
        const row = document.querySelector('[data-testid="sidebar-item"] .row') as HTMLElement;
        const lum = (c: string) => {
          const m = c.match(/[\d.]+/g)!.map(Number);
          const [r, g, b] = m.slice(0, 3).map((v) => ((v /= 255) <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
          return 0.2126 * r! + 0.7152 * g! + 0.0722 * b!;
        };
        let bg: HTMLElement | null = row;
        let back = "rgba(0, 0, 0, 0)";
        while (bg && /rgba\(.*, 0\)|transparent/.test(back)) {
          back = getComputedStyle(bg).backgroundColor;
          bg = bg.parentElement;
        }
        const a = lum(getComputedStyle(row).color);
        const b = lum(back);
        return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
      });
      expect(ratio).toBeGreaterThanOrEqual(4.5);
    });
  }

  test("density changes the row height, reduced motion switches the motion off", async ({ page }) => {
    await page.emulateMedia({ reducedMotion: "reduce" });
    await page.goto("/?open=1");
    const rowHeight = () => page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue("--rt-row-h").trim());
    expect(await rowHeight()).toBe("24px");
    expect(await page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue("--rt-motion-base").trim())).toBe("0ms");
    await page.keyboard.press("ControlOrMeta+,");
    await page.getByRole("navigation", { name: "Settings pages" }).getByRole("button", { name: "Appearance" }).click();
    await page.getByTestId("density-comfortable").click();
    expect(await rowHeight()).toBe("30px");
    await page.getByTestId("theme-dark").click();
    await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  });
});

test.describe("W8-11 first start", () => {
  test("recents, a folder to drop, the address from the clipboard, AI off by default", async ({ page }) => {
    await page.goto("/");
    await expect(page.getByRole("heading", { name: "Welcome to RepoTailor" })).toBeVisible();
    await expect(page.getByTestId("recent-item").first()).toBeVisible();
    await expect(page.getByTestId("ai-later")).toHaveAttribute("aria-checked", "true");
    // A recent repository opens in one click.
    await page.getByTestId("recent-item").first().click();
    await expect(page.getByTestId("repository-view")).toBeVisible();
  });

  test("identity and choices are kept; the screen does not come back", async ({ page }) => {
    await page.goto("/");
    await page.getByLabel("Your name").fill("Ada Lovelace");
    await page.getByLabel("Your email").fill("ada@example.org");
    await page.getByTestId("density-comfortable").click();
    await page.getByTestId("first-run-done").click();
    await expect(page.getByTestId("first-run-setup")).toHaveCount(0);
    expect(await page.evaluate(() => document.documentElement.getAttribute("data-density"))).toBe("comfortable");
    await page.reload();
    await expect(page.getByTestId("first-run-setup")).toHaveCount(0);
    // Without a repository there is still a way forward, no blank window.
    await expect(page.getByRole("button", { name: "Open repository" }).first()).toBeVisible();
  });

  test("a dropped folder opens as a tab", async ({ page }) => {
    await page.goto("/");
    await page.evaluate(() => (window as unknown as { rptDrop: (p: string[]) => void }).rptDrop(["/Users/dev/src/requesttailor"]));
    await expect(page.getByTestId("repository-view")).toHaveAccessibleName("requesttailor");
  });
});

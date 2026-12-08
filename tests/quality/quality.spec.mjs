import { test, expect } from "@playwright/test";
import AxeBuilder from "@axe-core/playwright";

const ORIGIN = "http://127.0.0.1:4173";

function track(page) {
  const errors = [];
  const external = [];
  page.on("console", (message) => {
    if (message.type() === "error" && /Content Security Policy|Refused to/i.test(message.text())) {
      errors.push(message.text());
    }
  });
  page.on("pageerror", (error) => errors.push(String(error)));
  page.on("request", (request) => {
    const url = new URL(request.url());
    if ((url.protocol === "http:" || url.protocol === "https:") && url.origin !== ORIGIN) {
      external.push(request.url());
    }
  });
  return { errors, external };
}

test("home: no CSP errors, no external requests", async ({ page }) => {
  const { errors, external } = track(page);
  await page.goto("/");
  await page.waitForLoadState("networkidle");
  expect(errors).toEqual([]);
  expect(external).toEqual([]);
});

test("math: builder-marked span.sep-math loads MathJax", async ({ page }) => {
  const { errors } = track(page);
  await page.goto("/demo/math/");
  await expect(page.locator("mjx-container").first()).toBeVisible({ timeout: 20_000 });
  expect(errors).toEqual([]);
});

test("math: dollar fallback loads MathJax", async ({ page }) => {
  const { errors } = track(page);
  await page.goto("/demo/math-fallback/");
  await expect(page.locator("mjx-container").first()).toBeVisible({ timeout: 20_000 });
  expect(errors).toEqual([]);
});

test("search: Pagefind opens and returns demo text", async ({ page }) => {
  const { errors } = track(page);
  await page.goto("/");
  await page.locator("[data-search-open]").first().click();
  await expect(page.locator("#sep-search")).toBeVisible();
  await page.locator("[data-search-input]").fill("三栏");
  await expect(page.locator("[data-search-results] .sep-search-result").first()).toBeVisible({
    timeout: 15_000,
  });
  expect(errors).toEqual([]);
});

test("nav screen: focus stays inside, Escape returns to toggle", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("/demo/entry/");
  const toggle = page.locator("[data-nav-screen-toggle]");
  await toggle.click();
  const screen = page.locator("#sep-nav-screen");
  await expect(screen).toBeVisible();
  for (let i = 0; i < 12; i += 1) await page.keyboard.press("Tab");
  const inside = await page.evaluate(() =>
    document.querySelector("#sep-nav-screen")?.contains(document.activeElement),
  );
  expect(inside).toBe(true);
  await page.keyboard.press("Escape");
  await expect(screen).toBeHidden();
  const returned = await page.evaluate(() =>
    document.activeElement?.hasAttribute("data-nav-screen-toggle"),
  );
  expect(returned).toBe(true);
});

test("layout: 3 widths x 2 themes, no horizontal overflow", async ({ page }) => {
  for (const width of [360, 768, 1440]) {
    for (const theme of ["light", "dark"]) {
      await page.setViewportSize({ width, height: 900 });
      await page.goto(`/demo/entry/?theme=${theme}`);
      const metrics = await page.evaluate(() => {
        const info = (selector) => {
          const element = document.querySelector(selector);
          if (!element) return null;
          const rect = element.getBoundingClientRect();
          const style = getComputedStyle(element);
          const visible =
            style.display !== "none" &&
            style.visibility !== "hidden" &&
            rect.width > 0 &&
            rect.right > 0 &&
            rect.left < window.innerWidth;
          return { width: rect.width, height: rect.height, visible };
        };
        return {
          overflow: document.documentElement.scrollWidth - window.innerWidth,
          theme: document.documentElement.dataset.theme,
          header: info(".sep-header"),
          sidebar: info(".sep-sidebar"),
          main: info(".sep-main"),
          toc: info(".sep-toc"),
        };
      });
      expect(metrics.theme).toBe(theme);
      expect(metrics.overflow).toBeLessThanOrEqual(1);
      expect(metrics.header.height).toBeGreaterThan(0);
      expect(metrics.main.width).toBeGreaterThan(250);
      if (width >= 1440) {
        expect(metrics.sidebar.visible).toBe(true);
        expect(metrics.toc.visible).toBe(true);
        expect(metrics.sidebar.width).toBeGreaterThan(150);
        expect(metrics.toc.width).toBeGreaterThan(100);
      }
      if (width < 960) expect(metrics.sidebar.visible).toBe(false);
      if (width < 1280) expect(metrics.toc.visible).toBe(false);
    }
  }
});

test("404: status and CSP", async ({ page }) => {
  const response = await page.goto("/no-such-page/");
  expect(response?.status()).toBe(404);
  await expect(page.locator('meta[http-equiv="Content-Security-Policy"]')).toHaveCount(1);
});

for (const path of ["/", "/demo/entry/"]) {
  test(`axe: ${path}`, async ({ page }) => {
    await page.goto(path);
    const results = await new AxeBuilder({ page }).withTags(["wcag2a", "wcag2aa"]).analyze();
    if (results.violations.length) {
      console.error(JSON.stringify(results.violations.map((v) => ({ id: v.id, nodes: v.nodes.length })), null, 2));
    }
    expect(results.violations).toEqual([]);
  });
}

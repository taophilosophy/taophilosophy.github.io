import { test, expect, devices } from "@playwright/test";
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

test("search: 截断回退不冒充命中（xxxx）", async ({ page }) => {
  const { errors } = track(page);
  await page.goto("/");
  await page.locator("[data-search-open]").first().click();
  await page.locator("[data-search-input]").fill("xxxx");
  await expect(page.locator("[data-search-results] .sep-search-empty")).toBeVisible({
    timeout: 15_000,
  });
  await expect(page.locator("[data-search-results] .sep-search-result")).toHaveCount(0);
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

// 移动端三项：搜索空白处返回、抽屉压在实底顶栏下且无滚动条、编辑此页 44px 触控目标。
// 复刻 VitePress 移动端行为（2026-12-10 用户指令）。
test.describe("mobile parity", () => {
  const pixel = devices["Pixel 5"];
  test.use({
    viewport: pixel.viewport,
    isMobile: pixel.isMobile,
    hasTouch: pixel.hasTouch,
    deviceScaleFactor: pixel.deviceScaleFactor,
    userAgent: pixel.userAgent,
  });

  test("search: tapping outside the bar closes the dialog", async ({ page }) => {
    await page.goto("/");
    await page.locator("[data-search-open]").first().click();
    const dialog = page.locator("#sep-search");
    await expect(dialog).toBeVisible();
    // 搜索栏内点击（输入框）不关闭
    await page.locator("[data-search-input]").click();
    await expect(dialog).toBeVisible();
    // 结果区下方空白：关闭（整屏 dialog 没有 backdrop，用坐标点可视区底部空白）
    const innerHeight = await page.evaluate(() => window.innerHeight);
    await page.mouse.click(196, innerHeight - 40);
    await expect(dialog).toBeHidden();
  });

  test("sidebar: drawer under an opaque header, no scrollbar, no stray menu button", async ({ page }) => {
    await page.goto("/demo/entry/");
    await page.locator("[data-sidebar-toggle]").click();
    await page.waitForTimeout(400); // 顶栏底色有 0.25s 过渡
    const state = await page.evaluate(() => {
      const sidebar = document.querySelector(".sep-sidebar");
      const header = document.querySelector(".sep-header");
      const local = document.querySelector(".sep-local-nav");
      const sr = sidebar.getBoundingClientRect();
      const hr = header.getBoundingClientRect();
      return {
        menuLabel: document.querySelector(".sep-local-nav-menu")?.textContent.trim(),
        scrollbar: getComputedStyle(sidebar).scrollbarWidth,
        localVisibility: getComputedStyle(local).visibility,
        sidebarTop: Math.round(sr.top),
        headerBottom: Math.round(hr.bottom),
        headerBg: getComputedStyle(header).backgroundColor,
      };
    });
    expect(state.menuLabel).toBe("菜单");
    expect(state.scrollbar).toBe("none");
    expect(state.localVisibility).toBe("hidden");
    expect(state.sidebarTop).toBeGreaterThanOrEqual(state.headerBottom - 1);
    expect(state.headerBg).not.toBe("rgba(0, 0, 0, 0)");
  });

  test("edit link: visible with a 44px touch target", async ({ page }) => {
    await page.goto("/demo/entry/");
    const link = page.locator(".sep-edit-link");
    await expect(link).toBeVisible();
    const box = await link.boundingBox();
    expect(box.height).toBeGreaterThanOrEqual(44);
    await expect(link).toHaveAttribute("href", /content\/demo\/entry\.md$/);
  });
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

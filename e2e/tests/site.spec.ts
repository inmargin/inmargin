import { expect, test } from "@playwright/test";

const SITE = "http://localhost:41715";
const PAGES = ["", "/pt", "/es"].flatMap((l) => ["", "/direct", "/privacy"].map((p) => `${l}${p}` || "/"));

test("every page is in its language, says where the others are, and fits a phone", async ({ page }) => {
  const errors: string[] = [];
  page.on("pageerror", (e) => errors.push(e.message));
  await page.setViewportSize({ width: 390, height: 844 });
  for (const path of PAGES) {
    await page.goto(SITE + path);
    await expect(page.locator("html")).toHaveAttribute("lang", path.startsWith("/pt") ? "pt-BR" : path.startsWith("/es") ? "es-419" : "en-US");
    await expect(page.locator("h1")).toBeVisible();
    await expect(page.locator('link[rel="alternate"][hreflang]')).toHaveCount(4);
    await expect(page.locator('meta[name="robots"]')).toHaveCount(path.endsWith("/direct") ? 1 : 0);
    expect(await page.evaluate(() => document.documentElement.scrollWidth), path).toBeLessThanOrEqual(390);
  }
  expect(errors).toEqual([]);
});

test("the examples can be tried, and the downloads are the released files", async ({ page }) => {
  await page.goto(SITE);
  await page.getByRole("button", { name: /until Friday/ }).hover();
  await expect(page.locator(".note")).toContainText("deadline");
  await page.getByRole("button", { name: "Fix all" }).click();
  await expect(page.locator(".pink ins").first()).toHaveText("the");
  await page.getByRole("button", { name: /Give me a hint/ }).click();
  await page.getByRole("button", { name: "Show answer" }).click();
  await page.getByRole("button", { name: "Fix it", exact: true }).click();
  await expect(page.locator(".fd ins")).toHaveText("depend on");
  await expect(page.getByRole("link", { name: "Download for Mac" }).first()).toHaveAttribute("href", /latest\/download\/InMargin\.dmg$/);
  await expect(page.locator('[data-umami-event="download"][data-umami-event-os="windows"]').first()).toHaveAttribute("href", /InMargin-setup\.exe$/);
  expect((await page.goto(`${SITE}/nothing-here`))!.status()).toBe(404);
});

test("where a visit came from goes along to the app", async ({ page }) => {
  await page.goto(`${SITE}/pt?utm_source=instagram&utm_medium=social&email=a@b.c`);
  await expect(page.getByRole("link", { name: "Entrar" })).toHaveAttribute("href", /utm_source=instagram&utm_medium=social$/);
});

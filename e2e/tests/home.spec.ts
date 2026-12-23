import { expect, test } from "../fixtures";

const DAY = 86_400_000;
const ago = (days: number) => new Date(Date.now() - days * DAY).toISOString();
const depend = (text: string, at: number) => [text, { language: "en", captured_at: ago(at), issues: [{ original: "depend of", fix: "depend on", category: "preposition", severity: "error", hint: "Check the preposition.", explanation: "You depend on something.",
  start: text.indexOf("depend of"), end: text.indexOf("depend of") + 9 }] }] as const;

test("nothing written yet: a sentence can be tried, and the app downloaded", async ({ page, user }) => {
  // Only our marks there: the browser's own spellcheck would underline it too.
  await expect(page.getByLabel("A message you’re about to send")).toHaveAttribute("spellcheck", "false");
  await page.getByLabel("A message you’re about to send").fill("It will depend of the review.");
  await page.getByRole("button", { name: "Check" }).click();
  await expect(page.locator(".entry mark")).toHaveText("depend of");
  await expect(page.locator(".entry .fix ins")).toHaveText("on");
  await expect(page.getByRole("link", { name: "Download for Mac" })).toHaveAttribute("href", /InMargin\.dmg$/);
  // Trying isn't writing: nothing was kept.
  await page.getByRole("link", { name: "Writing" }).click();
  await expect(page.getByText("Nothing written yet.")).toBeVisible();
});

test("opens on the mistake that came back most, its answer one click away", async ({ page, user }) => {
  await user.sent(...depend("It will depend of the review.", 0));
  await user.sent(...depend("Dates depend of the client.", 1));
  await user.sent("The deploy went fine.", { language: "en", issues: [] });
  await page.reload();
  const top = page.locator(".top");
  await expect(top.getByRole("heading")).toHaveText("What came back most this week");
  await expect(top.locator("mark")).toHaveCount(2);
  await expect(top).toContainText("Check the preposition.");
  await expect(top).not.toContainText("depend on");
  await top.getByRole("button", { name: "Show answer" }).click();
  await expect(top).toContainText("You depend on something.");
  await expect(top.locator("ins")).toHaveText(["on", "on"]);
  await top.getByRole("link", { name: "Every time (2)" }).click();
  await expect(page.locator(".occurrences li")).toHaveCount(2);
});

test("a mistake made once doesn't keep coming back, and an old one is out of sight", async ({ page, user }) => {
  await user.sent(...depend("It will depend of the review.", 40));
  await user.sent(...depend("It may depend of the plan.", 45));
  await user.sent("Can you explain me the rest?");
  await page.reload();
  await expect(page.locator(".top").getByRole("heading")).toHaveText("What comes back most");
  await expect(page.locator(".gone li")).toHaveCount(1);
  await expect(page.locator(".gone")).toContainText("depend");
  await expect(page.locator(".top, .gone").filter({ hasText: "explain" })).toHaveCount(0);
});

test("mistakes every 100 words, from the first week written to the last", async ({ page, user }) => {
  await user.sent(...depend("It will all depend of the review we had on Monday.", 15));   // 1 in 11 words
  await user.sent("The deploy went fine.", { language: "en", issues: [] });
  await page.reload();
  await expect(page.locator(".rate .trend")).toHaveText("Last 3 weeks: from 9.1 to 0");
  await expect(page.locator(".bars i")).toHaveCount(3);
});

test("the app speaks the language picked, also after signing out", async ({ page, user }) => {
  await page.getByLabel("Language").selectOption("pt");
  await expect(page.getByRole("heading", { name: "Escreva uma frase para ver como funciona." })).toBeVisible();
  await page.reload();
  await expect(page.getByRole("link", { name: "Erros" })).toBeVisible();
  await page.getByRole("button", { name: "Sair" }).click();
  await page.getByRole("button", { name: "Entrar" }).click();
  await expect(page.getByRole("heading", { name: "Entrar" })).toBeVisible();
  await expect(page.getByLabel("Senha")).toBeVisible();
});

test("every page fits a phone, in every language", async ({ page, user }) => {
  await user.sent("I'm agree, it will depend of the review.");
  await page.setViewportSize({ width: 390, height: 844 });
  for (const lang of ["en", "pt", "es"]) {
    await page.locator(".lang").selectOption(lang);
    for (const path of ["/", "/writing", "/mistakes", "/dictionary", "/agents"]) {
      await page.goto(path);
      await expect(page.locator("main h1").first()).toBeVisible();
      expect(await page.evaluate(() => document.documentElement.scrollWidth), `${lang} ${path}`).toBeLessThanOrEqual(390);
    }
  }
});

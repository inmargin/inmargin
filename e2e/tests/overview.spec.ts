import { expect, test } from "../fixtures";

const DAY = 86_400_000;
const ago = (days: number) => new Date(Date.now() - days * DAY).toISOString();

test("fewer mistakes than the 30 days before reads as fewer", async ({ page, user }) => {
  await user.sent("It will depend of the review.", { captured_at: ago(40) });
  await user.sent("The deploy went fine.");
  await page.reload();
  await expect(page.locator(".trend")).toHaveText(/^Fewer than the 30 days before/);
});

test("a mistake made once doesn't keep coming back", async ({ page, user }) => {
  await user.sent("I'm agree with the plan.");
  await user.sent("Yes, I'm agree. Can you explain me the rest?");
  await page.reload();
  await expect(page.locator(".pattern", { hasText: "I'm agree" })).toBeVisible();
  await expect(page.locator(".pattern", { hasText: "explain" })).toHaveCount(0);
});

test("one word is a word, not words", async ({ page, user }) => {
  await user.sent("Thanks", { language: "en", issues: [] });
  await page.reload();
  await expect(page.locator(".lede")).toContainText(/you wrote 1 word across 1 message/);
});

test("texts in no known language are counted, with no page of their own to open", async ({ page, user }) => {
  await user.sent("The deploy went fine.", { language: "en", issues: [] });
  await user.sent("Ok ok", { issues: [] });
  await page.reload();
  await expect(page.getByRole("row", { name: /English/ }).getByRole("link")).toBeVisible();
  await expect(page.getByRole("row", { name: /Unknown/ }).getByRole("link")).toHaveCount(0);
});

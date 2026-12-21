import { expect, test } from "../fixtures";

test("the same mistake on two days is one that keeps coming back", async ({ page, user }) => {
  await user.sent("I'm agree with the plan.", { captured_at: new Date(Date.now() - 86_400_000).toISOString() });
  await user.sent("Yes, I'm agree. Can you explain me the rest?");
  await page.getByRole("link", { name: "Mistakes", exact: true }).click();
  await expect(page.locator(".pattern")).toHaveCount(2);

  await page.getByLabel("Only the ones that came back another day").check();
  await expect(page.locator(".pattern")).toHaveCount(1);
  await expect(page.locator(".pattern .times")).toHaveText("2×");
  await page.locator(".pattern a").click();
  await expect(page.locator(".occurrences li")).toHaveCount(2);
});

test("twice on the same day is not a habit yet", async ({ page, user }) => {
  await user.sent("I'm agree with the plan.");
  await user.sent("Yes, I'm agree. Can you explain me the rest?");
  await page.getByRole("link", { name: "Mistakes", exact: true }).click();
  await expect(page.locator(".pattern")).toHaveCount(2);
  await page.getByLabel("Only the ones that came back another day").check();
  await expect(page.locator(".pattern")).toHaveCount(0);
});

test("a mistake's page counts every time it was made", async ({ page, user }) => {
  const issue = { original: "depend of", fix: "depend on", category: "preposition", severity: "error", hint: "Check the preposition.", explanation: "You depend on something.", start: 8, end: 17 };
  for (let i = 1; i <= 6; i++) await user.sent(`It will depend of review ${i}.`, { language: "en", issues: [issue] });
  await page.getByRole("link", { name: "Mistakes", exact: true }).click();
  await expect(page.locator(".pattern .times")).toHaveText("6×");
  await page.locator(".pattern a").click();
  await expect(page.locator(".occurrences li")).toHaveCount(6);
  await expect(page.locator(".trend")).toContainText("6 times");
});

test("opening a mistake and going back keeps the language", async ({ page, user }) => {
  await user.sent("It will depend of the review.", { language: "en" });
  await user.sent("Já fazem dois anos que não mudamos isso.", { language: "pt" });
  await page.getByRole("link", { name: "Mistakes", exact: true }).click();
  await page.getByRole("group", { name: "Language" }).getByRole("link", { name: "Portuguese" }).click();
  await expect(page.locator(".pattern")).toHaveCount(1);
  await page.locator(".pattern a").click();
  await expect(page.locator(".occurrences li")).toHaveCount(1);
  await page.getByRole("main").getByRole("link", { name: "Mistakes" }).click();
  await expect(page.getByRole("heading", { name: "Mistakes" })).toBeVisible();
  await expect(page.locator(".pattern")).toHaveCount(1);
});

test("the mistakes of one kind can be seen alone", async ({ page, user }) => {
  await user.sent("I'm agree, it will depend of the review.");
  await page.getByRole("link", { name: "Mistakes", exact: true }).click();
  await expect(page.locator(".pattern")).toHaveCount(2);
  await page.getByRole("button", { name: "Preposition" }).click();
  await expect(page.locator(".pattern")).toHaveCount(1);
  await expect(page.locator(".pattern")).toContainText("depend");
});

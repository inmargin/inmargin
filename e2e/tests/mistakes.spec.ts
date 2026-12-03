import { expect, test } from "../fixtures";

test("the same mistake made twice is one that keeps coming back", async ({ page, user }) => {
  await user.sent("I'm agree with the plan.");
  await user.sent("Yes, I'm agree. Can you explain me the rest?");
  await page.getByRole("link", { name: "Mistakes", exact: true }).click();
  await expect(page.locator(".pattern")).toHaveCount(2);

  await page.getByLabel("Only the ones made more than once").check();
  await expect(page.locator(".pattern")).toHaveCount(1);
  await expect(page.locator(".pattern .count")).toHaveText("2×");
  await page.locator(".pattern a").click();
  await expect(page.locator(".occurrences li")).toHaveCount(2);
});

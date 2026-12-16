import { randomUUID } from "node:crypto";
import { expect, PASSWORD, signUp, test } from "../fixtures";

test("a term in the dictionary isn't marked, until it is removed", async ({ page, user }) => {
  const notes = page.locator(".entry").first().locator(".note");
  await page.getByRole("link", { name: "Dictionary" }).click();
  await page.getByLabel("A name or a term").fill("Hompp");
  await page.getByRole("button", { name: "Add" }).click();
  await expect(page.getByRole("listitem").filter({ hasText: "Hompp" })).toBeVisible();

  await user.sent("The hompp will depend of the review.");
  await page.getByRole("link", { name: "Writing" }).click();
  await expect(notes).toHaveCount(1);
  await expect(notes).toContainText("depend");

  await page.getByRole("link", { name: "Dictionary" }).click();
  await page.getByRole("button", { name: "Remove Hompp" }).click();
  await expect(page.getByText("Nothing here yet")).toBeVisible();
  await user.sent("The hompp will depend of the plan.");
  await page.getByRole("link", { name: "Writing" }).click();
  await expect(page.locator(".entry")).toHaveCount(2);
  await expect(notes).toHaveCount(2);
});

test("the dictionary keeps a term once, and after a reload", async ({ page, user }) => {
  await page.getByRole("link", { name: "Dictionary" }).click();
  for (const term of ["Credit Desk", "credit desk", "Ana"]) {
    await page.getByLabel("A name or a term").fill(term);
    await page.getByRole("button", { name: "Add" }).click();
    await expect(page.getByLabel("A name or a term")).toHaveValue("");
  }
  await page.reload();
  await expect(page.locator(".dictionary li span")).toHaveText(["Ana", "Credit Desk"]);
});

test("a double click on Remove removes the term, with no error", async ({ page, user }) => {
  await page.getByRole("link", { name: "Dictionary" }).click();
  await page.getByLabel("A name or a term").fill("Hompp");
  await page.getByRole("button", { name: "Add" }).click();
  const deletes: number[] = [];
  page.on("response", (r) => { if (r.request().method() === "DELETE") deletes.push(r.status()); });
  await page.getByRole("button", { name: "Remove Hompp" }).dblclick();
  await expect(page.getByText("Nothing here yet")).toBeVisible();
  await page.waitForLoadState("networkidle");
  expect(deletes.length).toBeGreaterThan(0);
  await expect(page.locator(".error")).toHaveCount(0);
});

test("a double click on Remove removes one term, not the next one too", async ({ page, user }) => {
  await page.getByRole("link", { name: "Dictionary" }).click();
  for (const term of ["Ana", "Bia"]) {
    await page.getByLabel("A name or a term").fill(term);
    await page.getByRole("button", { name: "Add" }).click();
    await expect(page.getByRole("listitem").filter({ hasText: term })).toBeVisible();
  }
  const { x, y, width, height } = (await page.getByRole("button", { name: "Remove Ana" }).boundingBox())!;
  await page.mouse.click(x + width / 2, y + height / 2);
  await expect(page.locator(".dictionary li span")).toHaveText(["Bia"]);
  // The second click of the two, once Bia's row is under the mouse.
  await page.mouse.down({ clickCount: 2 });
  await page.mouse.up({ clickCount: 2 });
  await page.waitForLoadState("networkidle");
  await page.reload();
  await expect(page.locator(".dictionary li span")).toHaveText(["Bia"]);
});

test("a term removed somewhere else meanwhile goes with no error", async ({ page, user }) => {
  await page.getByRole("link", { name: "Dictionary" }).click();
  await page.getByLabel("A name or a term").fill("Hompp");
  await page.getByRole("button", { name: "Add" }).click();
  const remove = page.getByRole("button", { name: "Remove Hompp" });
  await expect(remove).toBeVisible();
  await page.evaluate(async () => {
    const headers = { authorization: `Bearer ${JSON.parse(localStorage.getItem("inmargin.tokens")!).access}` }, url = "http://localhost:41711/v1/dictionary";
    const { items } = await (await fetch(url, { headers })).json();
    await fetch(`${url}/${items[0].id}`, { method: "DELETE", headers });
  });
  await remove.click();
  await expect(page.getByText("Nothing here yet")).toBeVisible();
  await expect(page.locator(".error")).toHaveCount(0);
});

test("a person's dictionary isn't another's, and is there after signing in again", async ({ page, user }) => {
  const add = async (term: string) => {
    await page.getByRole("link", { name: "Dictionary" }).click();
    await page.getByLabel("A name or a term").fill(term);
    await page.getByRole("button", { name: "Add" }).click();
    await expect(page.getByRole("listitem").filter({ hasText: term })).toBeVisible();
  };
  await add("Hompp");
  await page.getByRole("button", { name: "Sign out" }).click();
  await expect(page.getByRole("button", { name: "Sign in" })).toBeVisible();
  await signUp(page, `e2e+${randomUUID()}@inmargin.dev`);
  await page.getByRole("link", { name: "Dictionary" }).click();
  await expect(page.getByText("Nothing here yet")).toBeVisible();
  await page.getByRole("button", { name: "Sign out" }).click();
  await page.getByRole("button", { name: "Sign in" }).click();
  await page.getByLabel("Email").fill(user.email);
  await page.getByLabel("Password").fill(PASSWORD);
  await page.getByRole("button", { name: "Sign in" }).click();
  await page.getByRole("link", { name: "Dictionary" }).click();
  await expect(page.locator(".dictionary li span")).toHaveText(["Hompp"]);
});

import { expect, test } from "@playwright/test";
const password = "Fictional-Only-Password!2026";
test("production browser refuses vault storage", async ({ page }) => {
  await page.goto("/");
  await expect(
    page.getByRole("heading", { name: "Your vault belongs on your device." }),
  ).toBeVisible();
  await expect(page.getByLabel("Master password")).toHaveCount(0);
});
test("fictional desktop visual and functional route tour", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 1000 });
  await page.goto("/e2e/fixture.html");
  await expect(
    page.getByText("FICTIONAL TEST HARNESS", { exact: false }),
  ).toBeVisible();
  await page.screenshot({
    path: "evidence/ui-unlock-desktop.png",
    fullPage: true,
  });
  await page.getByLabel("Master password", { exact: true }).fill(password);
  await page.getByRole("button", { name: "Unlock vault", exact: true }).click();
  await page.getByRole("button", { name: /Fictional Mail reader/ }).click();
  await expect(
    page.getByRole("button", { name: "Reveal password" }),
  ).toBeVisible();
  await page.screenshot({
    path: "evidence/ui-vault-desktop.png",
    fullPage: true,
  });
  await page.keyboard.press("Escape");
  for (const label of [
    "Favorites",
    "Groups",
    "Password generator",
    "Import",
    "Backups",
    "Security check",
    "Settings",
    "Help & about",
  ]) {
    await page.getByRole("button", { name: label, exact: true }).click();
    await expect(page.locator("main h1")).toBeVisible();
    expect(
      await page.evaluate(
        () => document.documentElement.scrollWidth <= innerWidth,
      ),
    ).toBe(true);
  }
  await page.getByRole("button", { name: /Lock vault/ }).click();
  await expect(
    page.getByRole("heading", { name: "Welcome back." }),
  ).toBeVisible();
});
test("fictional narrow navigation focus and overflow", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("/e2e/fixture.html");
  await page.getByLabel("Master password", { exact: true }).fill(password);
  await page.getByRole("button", { name: "Unlock vault", exact: true }).click();
  await page.screenshot({
    path: "evidence/ui-vault-mobile.png",
    fullPage: true,
  });
  const open = page.getByRole("button", { name: "Open navigation" });
  await open.click();
  await expect(
    page.getByRole("button", { name: "Close navigation" }),
  ).toBeFocused();
  await page.keyboard.press("Shift+Tab");
  await expect(page.getByRole("button", { name: /Lock vault/ })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(open).toBeFocused();
  await open.click();
  await page.getByRole("button", { name: "Settings", exact: true }).click();
  await expect(page.locator("main h1")).toHaveText(
    "Your space, your settings.",
  );
  expect(
    await page.evaluate(
      () => document.documentElement.scrollWidth <= innerWidth,
    ),
  ).toBe(true);
});
test("fictional welcome/create/error journey", async ({ page }) => {
  await page.goto("/e2e/fixture.html?welcome=1");
  await expect(
    page.getByRole("heading", { name: "Keep what matters, close." }),
  ).toBeVisible();
  await page.screenshot({ path: "evidence/ui-welcome.png", fullPage: true });
  await page.getByRole("button", { name: /Create a vault/ }).click();
  await page.getByLabel("Master password", { exact: true }).fill(password);
  await page.getByLabel("Confirm master password").fill("Fictional mismatch");
  await expect(
    page.getByRole("button", { name: "Create encrypted vault" }),
  ).toBeDisabled();
  await page.getByLabel("Confirm master password").fill(password);
  await page.getByRole("button", { name: "Create encrypted vault" }).click();
  await expect(
    page.getByRole("heading", { name: /All entries/ }),
  ).toBeVisible();
});

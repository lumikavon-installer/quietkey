import { expect, test } from "@playwright/test";

const password = "Fictional-Only-Password!2026";
async function unlock(page: import("@playwright/test").Page) {
  await page.goto("/e2e/fixture.html");
  await page.getByLabel("Master password", { exact: true }).fill(password);
  await page.getByRole("button", { name: "Unlock vault", exact: true }).click();
  await expect(
    page.getByRole("heading", { name: /All entries/ }),
  ).toBeVisible();
}

test("create restarts with a masked password and validates UTF-8 limits", async ({
  page,
}) => {
  await page.goto("/e2e/fixture.html?welcome=1");
  await page.getByRole("button", { name: /Create a vault/ }).click();
  await page.getByRole("button", { name: "Show master password" }).click();
  await page.getByRole("button", { name: "Back", exact: true }).click();
  await page.getByRole("button", { name: /Create a vault/ }).click();
  await expect(
    page.getByLabel("Master password", { exact: true }),
  ).toHaveAttribute("type", "password");
  await page.getByLabel("Master password", { exact: true }).fill(password);
  await page.getByLabel("Confirm master password").fill(password);
  await page.getByLabel("Vault name").fill("静".repeat(43));
  await expect(
    page.getByRole("button", { name: "Create encrypted vault" }),
  ).toBeDisabled();
  await page.getByLabel("Vault name").fill("Fictional browser review");
  await page.getByRole("button", { name: "Create encrypted vault" }).click();
  await expect(
    page.getByRole("heading", { name: /All entries/ }),
  ).toBeVisible();
});

test("grouped creation retains its group and filtering removes excluded details", async ({
  page,
}) => {
  await unlock(page);
  await page.getByRole("button", { name: "Groups", exact: true }).click();
  await page.getByRole("button", { name: "Personal", exact: true }).click();
  const opener = page.getByRole("button", { name: "＋ New entry" });
  await opener.click();
  await expect(page.getByLabel("Group", { exact: true })).toHaveValue("g1");
  await page
    .getByLabel("Title", { exact: true })
    .fill("Fictional grouped browser entry");
  await page.getByRole("button", { name: "Save entry", exact: true }).click();
  await page
    .getByRole("button", { name: /Fictional grouped browser entry/ })
    .click();
  await expect(
    page.getByRole("heading", {
      name: "Fictional grouped browser entry",
      exact: true,
    }),
  ).toBeVisible();
  await page.keyboard.press("Escape");
  await page
    .getByRole("textbox", { name: "Search entries" })
    .fill("Fictional Mail");
  await expect(
    page.getByRole("heading", {
      name: "Fictional grouped browser entry",
      exact: true,
    }),
  ).toHaveCount(0);
  await page.getByRole("textbox", { name: "Search entries" }).fill("");
  await opener.click();
  await page.getByRole("button", { name: "Cancel", exact: true }).click();
  await expect(opener).toBeFocused();
});

test("favorites creation and removal maintain the visible collection", async ({
  page,
}) => {
  await unlock(page);
  await page.getByRole("button", { name: "Favorites", exact: true }).click();
  await page.getByRole("button", { name: "Add your first entry" }).click();
  await expect(page.getByLabel("Keep in favorites")).toBeChecked();
  await page
    .getByLabel("Title", { exact: true })
    .fill("Fictional browser favorite");
  await page.getByRole("button", { name: "Save entry", exact: true }).click();
  await page
    .getByRole("button", { name: /Fictional browser favorite/ })
    .click();
  await page.getByRole("button", { name: "Remove from favorites" }).click();
  await expect(
    page.getByRole("heading", { name: "No favorites yet" }),
  ).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Reveal password" }),
  ).toHaveCount(0);
});

test("generator clears stale output when requirements change", async ({
  page,
}) => {
  await unlock(page);
  await page
    .getByRole("button", { name: "Password generator", exact: true })
    .click();
  await page
    .getByRole("button", { name: "Generate password", exact: true })
    .click();
  await expect(
    page.getByRole("button", { name: "Copy generated password" }),
  ).toBeEnabled();
  await page.getByRole("checkbox", { name: "Symbols !@#" }).uncheck();
  await expect(
    page.getByRole("button", { name: "Copy generated password" }),
  ).toBeDisabled();
  await expect(
    page.getByText("Your next strong password", { exact: true }),
  ).toBeVisible();
});

test("import replacement requires a new explicit review", async ({ page }) => {
  await unlock(page);
  await page.getByRole("button", { name: "Import", exact: true }).click();
  await page.getByRole("button", { name: "Choose local file" }).click();
  await page.getByRole("button", { name: "Apply column mapping" }).click();
  const reviewed = page.getByRole("checkbox", {
    name: /I reviewed this import/,
  });
  await reviewed.check();
  await expect(
    page.getByRole("button", { name: "Import entries", exact: true }),
  ).toBeEnabled();
  await page
    .getByLabel("When an entry already exists")
    .selectOption("overwrite");
  await expect(reviewed).not.toBeChecked();
  await expect(
    page.getByRole("button", { name: "Import entries", exact: true }),
  ).toBeDisabled();
  await reviewed.check();
  await page
    .getByRole("button", { name: "Import entries", exact: true })
    .click();
  await expect(
    page.getByRole("heading", { name: "Your entries are home." }),
  ).toBeVisible();
});

test("restore isolates the background and backup returns an explicit receipt", async ({
  page,
}) => {
  await page.goto("/e2e/fixture.html");
  await page
    .getByRole("button", { name: "Restore from an encrypted backup" })
    .click();
  const dialog = page.getByRole("dialog", {
    name: "Restore an encrypted backup",
  });
  await expect(dialog).toBeVisible();
  expect(
    await page
      .locator(".auth-card")
      .evaluate((element) => element.closest("[inert]") !== null),
  ).toBe(true);
  await dialog.getByRole("button", { name: "Choose encrypted backup" }).click();
  await dialog.getByLabel("Backup master password").fill(password);
  await expect(
    dialog.getByRole("button", { name: "Restore vault", exact: true }),
  ).toBeDisabled();
  await dialog.getByRole("checkbox", { name: /I understand/ }).check();
  await dialog
    .getByRole("button", { name: "Restore vault", exact: true })
    .click();
  await expect(
    page.getByRole("heading", { name: /All entries/ }),
  ).toBeVisible();
  await page.getByRole("button", { name: "Backups", exact: true }).click();
  await page.getByRole("button", { name: "Create encrypted backup" }).click();
  await expect(page.getByText(/Backup saved at/)).toBeVisible();
});

test("settings, security links and Help shortcuts complete a cross-page journey", async ({
  page,
}) => {
  await unlock(page);
  await page.getByRole("button", { name: "Settings", exact: true }).click();
  await page.getByRole("tab", { name: "Privacy & appearance" }).click();
  await page.getByLabel("Appearance", { exact: true }).selectOption("dark");
  await page
    .getByRole("button", { name: "Save settings", exact: true })
    .click();
  await expect(
    page.getByText("Settings saved.", { exact: true }),
  ).toBeVisible();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  await page
    .getByRole("button", { name: "Security check", exact: true })
    .click();
  await page.getByRole("button", { name: "Review entry", exact: true }).click();
  await expect(
    page.getByRole("heading", { name: "Fictional Mail", exact: true }),
  ).toBeVisible();
  await page.keyboard.press("Escape");
  await page.getByRole("button", { name: "Help & about", exact: true }).click();
  await page.keyboard.press("Control+k");
  await expect(
    page.getByRole("textbox", { name: "Search entries" }),
  ).toBeFocused();
  await page.getByRole("button", { name: "Help & about", exact: true }).click();
  await page.keyboard.press("Control+n");
  await expect(
    page.getByRole("dialog", { name: "New entry", exact: true }),
  ).toBeVisible();
  await page.keyboard.press("Control+l");
  await expect(
    page.getByRole("heading", { name: "Welcome back.", exact: true }),
  ).toBeVisible();
});

test("narrow view reaches every workspace page and focuses selected details", async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await unlock(page);
  await page.getByRole("button", { name: /Fictional Mail reader/ }).click();
  const details = page.getByRole("dialog", { name: "Entry details" });
  await expect(
    details.getByRole("button", { name: "Close dialog" }),
  ).toBeFocused();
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
    await page.getByRole("button", { name: "Open navigation" }).click();
    await page.getByRole("button", { name: label, exact: true }).click();
    await expect(page.locator("main h1")).toBeVisible();
    expect(
      await page.evaluate(
        () => document.documentElement.scrollWidth <= innerWidth,
      ),
    ).toBe(true);
  }
  await page.screenshot({
    path: "evidence/page-review/narrow-help.png",
    fullPage: true,
  });
});

for (const [from, to] of [
  [390, 1100],
  [1100, 390],
]) {
  test(`modal isolation survives resizing from ${from}px to ${to}px`, async ({
    page,
  }) => {
    await page.setViewportSize({ width: from, height: 844 });
    await unlock(page);
    await page.getByRole("button", { name: "＋ New entry" }).click();
    const root = page.locator("#root");
    await expect(root).toHaveAttribute("inert", "");
    await page.setViewportSize({ width: to, height: 844 });
    await expect(root).toHaveAttribute("inert", "");
    expect(
      await page
        .locator("aside.sidebar button.nav-item")
        .first()
        .evaluate((element) => {
          (element as HTMLElement).focus();
          return document.activeElement === element;
        }),
    ).toBe(false);
    await page.getByRole("button", { name: "Cancel", exact: true }).click();
    await expect(root).not.toHaveAttribute("inert", "");
    await expect(page.locator("aside.sidebar")).toHaveJSProperty(
      "inert",
      to <= 760,
    );
    if (to <= 760)
      await page.getByRole("button", { name: "Open navigation" }).click();
    await page.getByRole("button", { name: "Groups", exact: true }).click();
    await expect(
      page.getByRole("heading", { name: "Give everything a place." }),
    ).toBeVisible();
  });
}

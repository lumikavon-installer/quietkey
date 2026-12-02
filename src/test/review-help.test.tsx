import { StrictMode } from "react";
import { fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { App } from "../App";
import { VaultSession } from "../session";
import { fictionalPassword, FixtureBridge } from "./fixture";

const originalMatchMedia = window.matchMedia;
afterEach(() => {
  window.matchMedia = originalMatchMedia;
});

async function openHelp(narrow = false) {
  if (narrow) {
    window.matchMedia = vi.fn().mockImplementation((query: string) => ({
      matches: query === "(max-width: 760px)",
      media: query,
      onchange: null,
      addListener: vi.fn(),
      removeListener: vi.fn(),
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
      dispatchEvent: vi.fn(),
    }));
  }
  const bridge = new FixtureBridge();
  const session = new VaultSession(bridge);
  render(
    <StrictMode>
      <App session={session} />
    </StrictMode>,
  );
  const user = userEvent.setup();
  await user.type(
    await screen.findByLabelText("Master password"),
    fictionalPassword,
  );
  await user.click(screen.getByRole("button", { name: "Unlock vault" }));
  await screen.findByRole("heading", { name: /All entries/ });
  if (narrow)
    await user.click(screen.getByRole("button", { name: "Open navigation" }));
  await user.click(screen.getByRole("button", { name: "Help & about" }));
  await screen.findByRole("heading", { name: "Make yourself at home." });
  return { user, bridge, session };
}

// These assertions exercise the shortcuts where the Help view advertises them.
// K/N currently fail because their handlers exist only while Entries is mounted.
describe("Help review: documented shortcuts and narrow navigation", () => {
  it.each(["Control", "Meta"])(
    "finds an entry from Help using the advertised %s+K",
    async (modifier) => {
      const { user } = await openHelp();
      await user.keyboard(`{${modifier}>}k{/${modifier}}`);
      expect(
        screen.getByRole("textbox", { name: "Search entries" }),
      ).toHaveFocus();
    },
  );

  it.each(["Control", "Meta"])(
    "creates an entry from Help using the advertised %s+N",
    async (modifier) => {
      const { user } = await openHelp();
      await user.keyboard(`{${modifier}>}n{/${modifier}}`);
      expect(
        screen.getByRole("dialog", { name: "New entry" }),
      ).toBeInTheDocument();
      expect(screen.getByLabelText("Title")).toBeInTheDocument();
    },
  );

  it.each(["Control", "Meta"])(
    "locks from Help using %s+L and removes the workspace",
    async (modifier) => {
      const { user, bridge, session } = await openHelp();
      await user.keyboard(`{${modifier}>}l{/${modifier}}`);
      expect(bridge.calls).toContain("lock_vault");
      expect(session.getState().snapshot).toBeNull();
      expect(
        screen.queryByRole("heading", { name: "Make yourself at home." }),
      ).not.toBeInTheDocument();
      expect(
        await screen.findByLabelText("Master password"),
      ).toBeInTheDocument();
    },
  );

  it("restores mobile menu focus after choosing Help and traps/reverses navigation", async () => {
    const { user } = await openHelp(true);
    const opener = screen.getByRole("button", { name: "Open navigation" });
    const sidebar = document.getElementById("vault-navigation")!;
    expect(opener).toHaveFocus();
    expect(sidebar).toHaveAttribute("inert");
    expect(screen.getByRole("main")).not.toHaveAttribute("inert");
    expect(
      screen.getByRole("button", { name: "Help & about" }),
    ).toHaveAttribute("aria-current", "page");
    await user.click(opener);
    const dialog = screen.getByRole("dialog", { name: "Vault navigation" });
    expect(screen.getByRole("main")).toHaveAttribute("inert");
    expect(
      screen.getByRole("button", { name: "Close navigation" }),
    ).toHaveFocus();
    await user.keyboard("{Shift>}{Tab}{/Shift}");
    expect(screen.getByRole("button", { name: /Lock vault/ })).toHaveFocus();
    fireEvent.keyDown(dialog, { key: "Escape" });
    expect(sidebar).toHaveAttribute("inert");
    expect(opener).toHaveFocus();
    expect(
      screen.getByRole("heading", { name: "Make yourself at home." }),
    ).toBeInTheDocument();
  });

  it("exposes one page heading and all five informational card headings", async () => {
    await openHelp();
    expect(screen.getAllByRole("heading", { level: 1 })).toHaveLength(1);
    for (const name of [
      "Everyday essentials",
      "Your master password",
      "Backups that help",
      "Local does not mean invulnerable",
      "About quiet-key · 提示词",
    ]) {
      expect(
        screen.getByRole("heading", { name, level: 2 }),
      ).toBeInTheDocument();
    }
  });
});

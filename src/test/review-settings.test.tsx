import { StrictMode } from "react";
import {
  act,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "../App";
import { VaultSession } from "../session";
import type { ChangePasswordReceipt, CommandMap, Snapshot } from "../types";
import { deferred, fictionalPassword, FixtureBridge } from "./fixture";

const autoLock = "Auto-lock after inactivity (minutes)";
const clipboard = "Clear clipboard after (seconds)";
const reveal = "Hide revealed passwords after (seconds)";
const save = () => screen.getByRole("button", { name: "Save settings" });
const change = () =>
  within(screen.getByRole("dialog")).getByRole("button", {
    name: "Change master password",
  });
const input = (label: string) =>
  screen.getByLabelText(label) as HTMLInputElement;

async function openSettings(bridge = new FixtureBridge()) {
  const user = userEvent.setup();
  const session = new VaultSession(bridge);
  const view = render(
    <StrictMode>
      <App session={session} />
    </StrictMode>,
  );
  await user.type(
    await screen.findByLabelText("Master password"),
    fictionalPassword,
  );
  await user.click(screen.getByRole("button", { name: "Unlock vault" }));
  await user.click(await screen.findByRole("button", { name: "Settings" }));
  await user.click(screen.getByRole("tab", { name: "Privacy & appearance" }));
  return { user, bridge, session, ...view };
}

async function fillPasswords(
  user: ReturnType<typeof userEvent.setup>,
  current = fictionalPassword,
  next = "FictionalNewOnly!2026",
) {
  await user.click(screen.getByRole("tab", { name: "Master password" }));
  await user.click(
    screen.getByRole("button", { name: "Change master password" }),
  );
  await user.type(input("Current master password"), current);
  await user.type(input("New master password"), next);
  await user.type(input("Confirm new master password"), next);
}

describe("settings page functional review (fictional bridge only)", () => {
  it.each([
    { label: autoLock, key: "autoLockMinutes", min: 1, max: 120 },
    { label: clipboard, key: "clipboardSeconds", min: 5, max: 120 },
    { label: reveal, key: "revealSeconds", min: 5, max: 60 },
  ] as const)(
    "enforces integer boundaries and saves both endpoints for $key",
    async ({ label, key, min, max }) => {
      const { user, bridge } = await openSettings();
      const field = input(label);
      const initialCalls = bridge.calls.filter(
        (c) => c === "update_settings",
      ).length;
      for (const invalid of [
        String(min - 1),
        String(max + 1),
        String(min + 0.5),
        "",
      ]) {
        fireEvent.change(field, { target: { value: invalid } });
        expect(field.checkValidity()).toBe(false);
        await user.click(save());
        expect(
          bridge.calls.filter((c) => c === "update_settings"),
        ).toHaveLength(initialCalls);
      }
      for (const boundary of [min, max]) {
        fireEvent.change(field, { target: { value: String(boundary) } });
        expect(field.checkValidity()).toBe(true);
        await user.click(save());
        expect(await screen.findByText("Settings saved.")).toBeInTheDocument();
        expect(bridge.snapshot.settings[key]).toBe(boundary);
      }
      expect(bridge.snapshot.revision).toBe(3);
    },
  );

  it("applies every saved theme, defers unsaved appearance, and saves lock-on-blur", async () => {
    const { user, bridge } = await openSettings();
    expect(document.documentElement.dataset.theme).toBe("light");
    for (const theme of ["dark", "system", "light"] as const) {
      const previous = document.documentElement.dataset.theme;
      await user.selectOptions(screen.getByLabelText("Appearance"), theme);
      expect(document.documentElement.dataset.theme).toBe(previous);
      await user.click(save());
      expect(await screen.findByText("Settings saved.")).toBeInTheDocument();
      await waitFor(() =>
        expect(document.documentElement.dataset.theme).toBe(theme),
      );
      expect(bridge.snapshot.settings.theme).toBe(theme);
    }
    await user.click(
      screen.getByRole("checkbox", { name: "Lock when the app loses focus" }),
    );
    expect(screen.queryByText("Settings saved.")).not.toBeInTheDocument();
    await user.click(save());
    expect(await screen.findByText("Settings saved.")).toBeInTheDocument();
    expect(bridge.snapshot.settings.lockOnBlur).toBe(true);
  });

  it("disables both forms and deduplicates submissions while saving", async () => {
    const { user, bridge, container } = await openSettings();
    const pending = deferred<Snapshot>();
    bridge.hooks.set("update_settings", () => pending.promise);
    await user.dblClick(save());
    expect(bridge.calls.filter((c) => c === "update_settings")).toHaveLength(1);
    for (const control of container.querySelectorAll("input,select"))
      expect(control).toBeDisabled();
    expect(screen.getByRole("tablist")).toHaveAttribute("inert");
    await act(async () => pending.resolve({ ...bridge.snapshot, revision: 2 }));
    expect(await screen.findByText("Settings saved.")).toBeInTheDocument();
    expect(save()).toBeEnabled();
  });

  it("keeps the draft and offers no false success after an initial save rejection", async () => {
    const { user, bridge } = await openSettings();
    bridge.hooks.set("update_settings", async () => {
      throw {
        code: "VALIDATION",
        message: "Fictional native settings rejection.",
      };
    });
    fireEvent.change(input(autoLock), { target: { value: "10" } });
    await user.click(save());
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Fictional native settings rejection.",
    );
    expect(input(autoLock)).toHaveValue(10);
    expect(bridge.snapshot.settings.autoLockMinutes).toBe(5);
    expect(screen.queryByText("Settings saved.")).not.toBeInTheDocument();
  });

  it("removes an obsolete success notice when a later unchanged save fails", async () => {
    const { user, bridge } = await openSettings();
    await user.click(save());
    expect(await screen.findByText("Settings saved.")).toBeInTheDocument();
    bridge.hooks.set("update_settings", async () => {
      throw { code: "CONFLICT", message: "主库已被外部修改" };
    });
    await user.click(save());
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "主库已被外部修改",
    );
    expect(screen.queryByText("Settings saved.")).not.toBeInTheDocument();
  });

  it("rejects a stale draft without overwriting and recovers after reopening the form", async () => {
    const { user, bridge, session } = await openSettings();
    fireEvent.change(input(autoLock), { target: { value: "10" } });
    await act(async () => {
      await session.mutate("save_group", {
        group: { id: "", name: "Fictional concurrent group" },
        revision: 1,
      });
    });
    await user.click(save());
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Please reopen this form",
    );
    expect(input(autoLock)).toHaveValue(10);
    expect(bridge.snapshot.settings.autoLockMinutes).toBe(5);
    await user.click(screen.getByRole("button", { name: "Help & about" }));
    await user.click(screen.getByRole("button", { name: "Settings" }));
    await user.click(screen.getByRole("tab", { name: "Privacy & appearance" }));
    fireEvent.change(input(autoLock), { target: { value: "10" } });
    await user.click(save());
    expect(await screen.findByText("Settings saved.")).toBeInTheDocument();
    expect(bridge.snapshot.settings.autoLockMinutes).toBe(10);
    expect(bridge.snapshot.revision).toBe(3);
  });

  it("blocks short or mismatched new passwords and preserves Unicode and spaces exactly", async () => {
    const { user, bridge } = await openSettings();
    await fillPasswords(user, fictionalPassword, "🔑".repeat(11));
    expect(change()).toBeDisabled();
    expect(bridge.calls).not.toContain("change_master_password");
    const next = " 🔑".repeat(6);
    fireEvent.change(input("New master password"), { target: { value: next } });
    expect(change()).toBeDisabled();
    fireEvent.change(input("Confirm new master password"), {
      target: { value: next },
    });
    expect(change()).toBeEnabled();
    let request: unknown;
    bridge.hooks.set("change_master_password", async (value) => {
      request = value;
      return {
        changed: true,
        durabilityConfirmed: true,
        recoveryRekeyed: true,
        sessionLocked: false,
        warning: null,
      };
    });
    await user.click(change());
    expect(request).toEqual({
      currentPassword: fictionalPassword,
      newPassword: next,
    });
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Master password changed",
    );
    expect(
      screen.queryByLabelText("Current master password"),
    ).not.toBeInTheDocument();
  });

  it("allows correction after an incorrect current password, then clears secret inputs on the receipt event", async () => {
    const { user, bridge } = await openSettings();
    await fillPasswords(user, "FictionalWrongOnly!");
    await user.click(change());
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "master password is incorrect",
    );
    expect(input("New master password")).toHaveValue("FictionalNewOnly!2026");
    await user.clear(input("Current master password"));
    await user.type(input("Current master password"), fictionalPassword);
    await user.click(change());
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Master password changed",
    );
    expect(
      bridge.calls.filter((c) => c === "change_master_password"),
    ).toHaveLength(2);
    await user.click(screen.getByRole("button", { name: "Settings" }));
    await user.click(screen.getByRole("tab", { name: "Master password" }));
    await user.click(
      screen.getByRole("button", { name: "Change master password" }),
    );
    for (const label of [
      "Current master password",
      "New master password",
      "Confirm new master password",
    ])
      expect(input(label)).toHaveValue("");
  });

  it("retains a partial-rekey warning and clears settings when the receipt locks the session", async () => {
    const { user, bridge, session } = await openSettings();
    const receipt: ChangePasswordReceipt = {
      changed: true,
      durabilityConfirmed: false,
      recoveryRekeyed: false,
      sessionLocked: true,
      warning:
        "Fictional: live vault uses the new password; old recovery still needs the original password.",
    };
    bridge.hooks.set("change_master_password", async () => {
      bridge.emit("master-password-changed", receipt);
      return receipt;
    });
    await fillPasswords(user);
    await user.click(change());
    expect(await screen.findByRole("alert")).toHaveTextContent(
      receipt.warning!,
    );
    expect(session.getState().snapshot).toBeNull();
    expect(
      screen.getByRole("button", { name: "Unlock vault" }),
    ).toBeInTheDocument();
    expect(
      screen.queryByLabelText("New master password"),
    ).not.toBeInTheDocument();
  });

  it("discards late settings success after a native lock event", async () => {
    const { user, bridge, session } = await openSettings();
    const pending = deferred<CommandMap["update_settings"]["response"]>();
    bridge.hooks.set("update_settings", () => pending.promise);
    await user.click(save());
    await act(async () => bridge.emit("vault-locked", { reason: "idle" }));
    await act(async () => pending.resolve({ ...bridge.snapshot, revision: 2 }));
    expect(session.getState().snapshot).toBeNull();
    expect(screen.queryByText("Settings saved.")).not.toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Unlock vault" }),
    ).toBeInTheDocument();
  });
});

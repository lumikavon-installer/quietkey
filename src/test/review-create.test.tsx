import { StrictMode } from "react";
import { act, fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "../App";
import { VaultSession } from "../session";
import type { Snapshot } from "../types";
import { deferred, fictionalPassword, FixtureBridge } from "./fixture";

async function openCreate() {
  const bridge = new FixtureBridge();
  bridge.exists = false;
  const user = userEvent.setup();
  render(
    <StrictMode>
      <App session={new VaultSession(bridge)} />
    </StrictMode>,
  );
  await user.click(
    await screen.findByRole("button", { name: /Create a vault/ }),
  );
  return { bridge, user };
}
function enterPasswords(password = fictionalPassword, confirm = password) {
  fireEvent.change(screen.getByLabelText("Master password"), {
    target: { value: password },
  });
  fireEvent.change(screen.getByLabelText("Confirm master password"), {
    target: { value: confirm },
  });
}
function createButton() {
  return screen.getByRole("button", { name: "Create encrypted vault" });
}

describe("create page boundary review", () => {
  it("blocks a name whose UTF-8 size exceeds the native 128-byte contract", async () => {
    await openCreate();
    enterPasswords();
    // 43 ordinary Chinese characters fit the current HTML 80-unit limit,
    // but the native engine rejects their 129 UTF-8 bytes.
    fireEvent.change(screen.getByLabelText("Vault name"), {
      target: { value: "静".repeat(43) },
    });
    expect(createButton()).toBeDisabled();
  });

  it.each([
    ["ASCII", "a".repeat(4097)],
    ["astral Unicode", "🔑".repeat(1025)],
  ])(
    "blocks %s passwords exceeding the native 4096-byte contract",
    async (_label, password) => {
      await openCreate();
      enterPasswords(password);
      expect(createButton()).toBeDisabled();
    },
  );

  it("masks a fresh password after leaving and reopening create", async () => {
    const { user } = await openCreate();
    await user.click(
      screen.getByRole("button", { name: "Show master password" }),
    );
    await user.click(screen.getByRole("button", { name: "Back" }));
    await user.click(screen.getByRole("button", { name: /Create a vault/ }));
    enterPasswords();
    expect(screen.getByLabelText("Master password")).toHaveAttribute(
      "type",
      "password",
    );
  });

  it("clears a prior create error when starting a fresh create flow", async () => {
    const { bridge, user } = await openCreate();
    bridge.hooks.set("create_vault", async () => {
      throw { code: "IO", message: "Fictional create write failed." };
    });
    enterPasswords();
    await user.click(createButton());
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Fictional create write failed.",
    );
    await user.click(screen.getByRole("button", { name: "Back" }));
    await user.click(screen.getByRole("button", { name: /Create a vault/ }));
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("requires exact confirmation and rejects a blank name without sending create", async () => {
    const { bridge } = await openCreate();
    enterPasswords("  🔑🔑🔑🔑🔑🔑🔑🔑🔑🔑", "🔑🔑🔑🔑🔑🔑🔑🔑🔑🔑  ");
    expect(createButton()).toBeDisabled();
    expect(screen.getByRole("alert")).toHaveTextContent(
      "Passwords do not match.",
    );
    enterPasswords();
    fireEvent.change(screen.getByLabelText("Vault name"), {
      target: { value: " \t " },
    });
    expect(createButton()).toBeDisabled();
    expect(bridge.calls).not.toContain("create_vault");
  });

  it("disables navigation and duplicate submissions while create is pending, then allows retry", async () => {
    const { bridge, user } = await openCreate();
    const pending = deferred<Snapshot>();
    bridge.hooks.set("create_vault", () => pending.promise);
    enterPasswords();
    await user.click(createButton());
    const opening = screen.getByRole("button", { name: "Opening your vault…" });
    expect(opening).toBeDisabled();
    expect(screen.getByRole("button", { name: "Back" })).toBeDisabled();
    expect(
      screen.getByRole("button", { name: "Restore from an encrypted backup" }),
    ).toBeDisabled();
    expect(screen.getByLabelText("Vault name")).toBeDisabled();
    expect(screen.getByLabelText("Master password")).toBeDisabled();
    expect(screen.getByLabelText("Confirm master password")).toBeDisabled();
    // Exercise useTask's synchronous duplicate guard as well as disabled UI.
    fireEvent.submit(opening.closest("form")!);
    expect(
      bridge.calls.filter((command) => command === "create_vault"),
    ).toHaveLength(1);
    await act(async () =>
      pending.reject({
        code: "IO",
        message: "Fictional retryable create failure.",
      }),
    );
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Fictional retryable create failure.",
    );
    expect(createButton()).toBeEnabled();
    expect(screen.getByLabelText("Master password")).toHaveValue(
      fictionalPassword,
    );
    bridge.hooks.delete("create_vault");
    await user.click(createButton());
    await screen.findByRole("heading", { name: /All entries/ });
    expect(
      bridge.calls.filter((command) => command === "create_vault"),
    ).toHaveLength(2);
  });
});

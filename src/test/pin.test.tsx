import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it } from "vitest";
import { App } from "../App";
import { VaultSession } from "../session";
import { FixtureBridge, fictionalPassword } from "./fixture";
import { validPin } from "../Pin";

it.each([
  ["0000", true],
  ["12345", true],
  ["123456", true],
  ["012345678901", true],
  ["", false],
  ["123", false],
  ["1234567890123", false],
  ["12ab", false],
  [" 1234", false],
  ["1234\n", false],
  ["１２３４", false],
  ["١٢٣٤", false],
])("validates PIN %j as %s", (pin, expected) => {
  expect(validPin(pin as string)).toBe(expected);
});

it("validates PIN confirmation, configures PIN with the master password, and supports removal", async () => {
  const bridge = new FixtureBridge();
  const user = userEvent.setup();
  let configured = false;
  let request: unknown;
  bridge.hooks.set("gesture_status", async () => ({
    enabled: false,
    pinConfigured: configured,
    method: configured ? "pin" : "password",
  }));
  bridge.hooks.set("set_pin", async (value) => {
    configured = true;
    request = value;
    return null;
  });
  bridge.hooks.set("remove_pin", async () => {
    configured = false;
    return null;
  });
  render(<App session={new VaultSession(bridge)} />);
  await user.type(
    await screen.findByLabelText("Master password"),
    fictionalPassword,
  );
  await user.click(screen.getByRole("button", { name: "Unlock vault" }));
  await user.click(await screen.findByRole("button", { name: "Settings" }));
  await user.click(screen.getByRole("tab", { name: "Unlock methods" }));
  await user.selectOptions(
    screen.getByLabelText("Default unlock method"),
    "pin",
  );
  const dialog = await screen.findByRole("dialog", { name: "Set up PIN" });
  await user.type(
    within(dialog).getByLabelText("Current master password"),
    fictionalPassword,
  );
  await user.type(within(dialog).getByLabelText("PIN"), "123");
  await user.type(within(dialog).getByLabelText("Confirm PIN"), "1234");
  expect(
    within(dialog).getByRole("button", { name: "Save PIN" }),
  ).toBeDisabled();
  await user.type(within(dialog).getByLabelText("PIN"), "4");
  await user.click(within(dialog).getByRole("button", { name: "Save PIN" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(request).toEqual({ masterPassword: fictionalPassword, pin: "1234" });
  await waitFor(() =>
    expect(screen.getByLabelText("Default unlock method")).toHaveValue("pin"),
  );
  await user.click(screen.getByRole("button", { name: "Remove PIN" }));
  await waitFor(() =>
    expect(screen.getByLabelText("Default unlock method")).toHaveValue(
      "password",
    ),
  );
});

it.each([
  { pin: "1234", fails: false },
  { pin: "1234", fails: true },
  { pin: "012345678901", fails: false },
  { pin: "012345678901", fails: true },
])(
  "PIN main-window unlock handles $pin with failure=$fails",
  async ({ pin, fails }) => {
    const bridge = new FixtureBridge();
    const user = userEvent.setup();
    bridge.hooks.set("gesture_status", async () => ({
      enabled: false,
      pinEnabled: true,
      method: "pin",
    }));
    bridge.hooks.set("unlock_pin", async (value) => {
      expect(value).toEqual({ pin });
      if (fails) throw { code: "PIN_AUTH", message: "Incorrect PIN" };
      bridge.unlocked = true;
      return bridge.snapshot;
    });
    render(<App session={new VaultSession(bridge)} />);
    await user.type(await screen.findByLabelText("PIN"), pin);
    await user.click(screen.getByRole("button", { name: "Unlock vault" }));
    if (fails) {
      expect(
        await screen.findByLabelText("Master password"),
      ).toBeInTheDocument();
      expect(screen.getByRole("alert")).toHaveTextContent("Incorrect PIN");
    } else {
      expect(
        await screen.findByRole("button", { name: "Settings" }),
      ).toBeInTheDocument();
    }
  },
);

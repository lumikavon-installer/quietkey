import { StrictMode } from "react";
import {
  act,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "../App";
import { VaultSession } from "../session";
import type { GeneratorOptions } from "../types";
import { Generator } from "../views/Tools";
import { deferred, fictionalPassword, FixtureBridge } from "./fixture";

const fictionalGenerated = "Abcdef23456789!@#$%&*xyz";
const generate = () =>
  screen.getByRole("button", { name: "Generate password" });
const copy = () =>
  screen.getByRole("button", { name: "Copy generated password" });

function mountGenerator(bridge = new FixtureBridge()) {
  bridge.unlocked = true;
  const session = new VaultSession(bridge);
  render(
    <StrictMode>
      <Generator session={session} />
    </StrictMode>,
  );
  return { bridge, session, user: userEvent.setup() };
}

async function openGenerator(bridge = new FixtureBridge()) {
  const session = new VaultSession(bridge);
  const user = userEvent.setup();
  render(
    <StrictMode>
      <App session={session} />
    </StrictMode>,
  );
  await user.type(
    await screen.findByLabelText("Master password"),
    fictionalPassword,
  );
  await user.click(screen.getByRole("button", { name: "Unlock vault" }));
  await user.click(
    await screen.findByRole("button", { name: "Password generator" }),
  );
  return { bridge, session, user };
}

describe("independent password generator page review", () => {
  it("sends labeled options including length boundaries, and blocks an empty character selection", async () => {
    const { bridge, user } = mountGenerator();
    const requests: GeneratorOptions[] = [];
    bridge.hooks.set("generate_password", async (request) => {
      requests.push(request as GeneratorOptions);
      return fictionalGenerated;
    });
    expect(copy()).toBeDisabled();
    const range = screen.getByRole("slider", {
      name: "Length · 12 characters",
    });
    expect(range).toHaveAttribute("min", "8");
    expect(range).toHaveAttribute("max", "128");
    await user.click(generate());
    expect(requests[0]).toEqual({
      length: 12,
      uppercase: true,
      lowercase: true,
      digits: true,
      symbols: true,
      excludeAmbiguous: true,
    });
    for (const length of [8, 128]) {
      fireEvent.change(range, { target: { value: String(length) } });
      await user.click(generate());
      expect(requests.at(-1)?.length).toBe(length);
    }
    for (const label of [
      "Uppercase A–Z",
      "Lowercase a–z",
      "Numbers 0–9",
      "Symbols !@#",
    ]) {
      await user.click(screen.getByRole("checkbox", { name: label }));
    }
    expect(generate()).toBeDisabled();
    await user.click(screen.getByRole("checkbox", { name: "Numbers 0–9" }));
    await user.click(
      screen.getByRole("checkbox", { name: "Avoid lookalike characters" }),
    );
    await user.click(generate());
    expect(requests.at(-1)).toEqual({
      length: 128,
      uppercase: false,
      lowercase: false,
      digits: true,
      symbols: false,
      excludeAmbiguous: false,
    });
  });

  it("invalidates an existing output when the length or character policy changes", async () => {
    const { bridge, user } = mountGenerator();
    bridge.hooks.set("generate_password", async () => fictionalGenerated);
    await user.click(generate());
    expect(await screen.findByText(fictionalGenerated)).toBeInTheDocument();
    fireEvent.change(screen.getByRole("slider"), { target: { value: "128" } });
    await user.click(screen.getByRole("checkbox", { name: "Symbols !@#" }));
    expect(copy()).toBeDisabled();
    expect(screen.queryByText(fictionalGenerated)).not.toBeInTheDocument();
  });

  it("prevents a pending old-policy response from becoming copyable under a new policy", async () => {
    const { bridge, user } = mountGenerator();
    const pending = deferred<string>();
    let requested: GeneratorOptions | undefined;
    bridge.hooks.set("generate_password", (request) => {
      requested = request as GeneratorOptions;
      return pending.promise;
    });
    await user.click(generate());
    expect(requested?.length).toBe(12);
    const range = screen.getByRole("slider") as HTMLInputElement;
    if (!range.disabled) fireEvent.change(range, { target: { value: "128" } });
    await act(async () => pending.resolve(fictionalGenerated));
    const currentLength = Number(range.value);
    if (currentLength !== requested?.length) {
      expect(copy()).toBeDisabled();
      expect(screen.queryByText(fictionalGenerated)).not.toBeInTheDocument();
    } else {
      expect(await screen.findByText(fictionalGenerated)).toBeInTheDocument();
    }
  });

  it("serializes repeated generation and copies exactly the displayed password", async () => {
    const { bridge, user } = mountGenerator();
    const pending = deferred<string>();
    bridge.hooks.set("generate_password", () => pending.promise);
    let copied: unknown;
    bridge.hooks.set("copy_generated", async (request) => {
      copied = request;
      return null;
    });
    const button = generate();
    fireEvent.click(button);
    fireEvent.click(button);
    expect(button).toBeDisabled();
    expect(copy()).toBeDisabled();
    expect(
      bridge.calls.filter((command) => command === "generate_password"),
    ).toHaveLength(1);
    await act(async () => pending.resolve(fictionalGenerated));
    await user.click(copy());
    expect(copied).toEqual({ password: fictionalGenerated });
  });

  it("shows generation and clipboard errors and permits a successful retry", async () => {
    const { bridge, user } = mountGenerator();
    bridge.hooks.set("generate_password", async () => {
      throw {
        code: "RANDOM_FAILED",
        message: "Fictional secure randomness unavailable",
      };
    });
    await user.click(generate());
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Fictional secure randomness unavailable",
    );
    expect(copy()).toBeDisabled();
    bridge.hooks.set("generate_password", async () => fictionalGenerated);
    await user.click(generate());
    expect(await screen.findByText(fictionalGenerated)).toBeInTheDocument();
    bridge.hooks.set("copy_generated", async () => {
      throw { code: "CLIPBOARD", message: "Fictional clipboard unavailable" };
    });
    await user.click(copy());
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Fictional clipboard unavailable",
    );
    bridge.hooks.set("copy_generated", async () => null);
    await user.click(copy());
    await waitFor(() =>
      expect(screen.queryByRole("alert")).not.toBeInTheDocument(),
    );
    expect(copy()).toBeEnabled();
  });

  it("does not revive an old result after navigating away and returning", async () => {
    const { bridge, user } = await openGenerator();
    const pending = deferred<string>();
    bridge.hooks.set("generate_password", () => pending.promise);
    await user.click(generate());
    await user.click(screen.getByRole("button", { name: "Help & about" }));
    await user.click(
      screen.getByRole("button", { name: "Password generator" }),
    );
    await act(async () => pending.resolve(fictionalGenerated));
    expect(screen.queryByText(fictionalGenerated)).not.toBeInTheDocument();
    expect(copy()).toBeDisabled();
    expect(generate()).toBeEnabled();
  });

  it("drops a pending generated secret after lock and unlock", async () => {
    const { bridge, user } = await openGenerator();
    const pending = deferred<string>();
    bridge.hooks.set("generate_password", () => pending.promise);
    await user.click(generate());
    await act(async () => bridge.emit("vault-locked", { reason: "idle" }));
    await user.type(
      await screen.findByLabelText("Master password"),
      fictionalPassword,
    );
    await user.click(screen.getByRole("button", { name: "Unlock vault" }));
    await user.click(
      await screen.findByRole("button", { name: "Password generator" }),
    );
    await act(async () => pending.resolve(fictionalGenerated));
    expect(screen.queryByText(fictionalGenerated)).not.toBeInTheDocument();
    expect(copy()).toBeDisabled();
  });
});

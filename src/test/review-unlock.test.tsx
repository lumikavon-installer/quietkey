import { StrictMode } from "react";
import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "../App";
import { VaultSession } from "../session";
import type { Snapshot } from "../types";
import { deferred, fictionalPassword, FixtureBridge } from "./fixture";

async function locked() {
  const bridge = new FixtureBridge();
  const session = new VaultSession(bridge);
  render(
    <StrictMode>
      <App session={session} />
    </StrictMode>,
  );
  await screen.findByRole("heading", { name: "Welcome back." });
  return { bridge, session, user: userEvent.setup() };
}

describe("unlock page review", () => {
  it("discards an unlock response after a native lock and lets the fresh form retry", async () => {
    const { bridge, user } = await locked();
    const pending = deferred<Snapshot>();
    bridge.hooks.set("unlock_vault", () => pending.promise);
    await user.type(
      screen.getByLabelText("Master password"),
      fictionalPassword,
    );
    await user.click(screen.getByRole("button", { name: "Unlock vault" }));
    expect(screen.getByLabelText("Master password")).toBeDisabled();
    expect(
      screen.getByRole("button", { name: "Restore from an encrypted backup" }),
    ).toBeDisabled();
    await act(async () => bridge.emit("vault-locked", { reason: "window" }));
    expect(screen.getByLabelText("Master password")).toHaveValue("");
    await act(async () => pending.resolve(bridge.snapshot));
    expect(
      screen.getByRole("heading", { name: "Welcome back." }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("heading", { name: /All entries/ }),
    ).not.toBeInTheDocument();
    bridge.hooks.delete("unlock_vault");
    await user.type(
      screen.getByLabelText("Master password"),
      fictionalPassword,
    );
    await user.click(screen.getByRole("button", { name: "Unlock vault" }));
    await screen.findByRole("heading", { name: /All entries/ });
  });

  it("keeps the background unlock form unavailable to external focus while restore is open", async () => {
    const { bridge, user } = await locked();
    const password = screen.getByLabelText("Master password");
    await user.type(password, fictionalPassword);
    await user.click(
      screen.getByRole("button", { name: "Restore from an encrypted backup" }),
    );
    expect(
      screen.getByRole("dialog", { name: "Restore an encrypted backup" }),
    ).toBeInTheDocument();
    // Assistive technology can move focus independently of the dialog's Tab handler.
    // A modal must prevent that move from activating the background form.
    password.focus();
    await user.keyboard("{Enter}");
    expect(bridge.calls).not.toContain("unlock_vault");
  });
});

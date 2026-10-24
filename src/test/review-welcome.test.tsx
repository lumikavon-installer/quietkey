import { StrictMode } from "react";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it } from "vitest";
import { App } from "../App";
import { VaultSession } from "../session";
import { FixtureBridge } from "./fixture";

it("masks a fresh master password after abandoning creation through welcome", async () => {
  const bridge = new FixtureBridge();
  bridge.exists = false;
  const user = userEvent.setup();
  render(
    <StrictMode>
      <App session={new VaultSession(bridge)} />
    </StrictMode>,
  );
  await screen.findByRole("heading", { name: "Keep what matters, close." });
  await user.click(screen.getByRole("button", { name: /Create a vault/ }));
  await user.type(
    screen.getByLabelText("Master password"),
    "Fictional abandoned secret",
  );
  await user.click(
    screen.getByRole("button", { name: "Show master password" }),
  );
  expect(screen.getByLabelText("Master password")).toHaveAttribute(
    "type",
    "text",
  );
  await user.click(screen.getByRole("button", { name: "Back" }));
  expect(
    screen.getByRole("heading", { name: "Keep what matters, close." }),
  ).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: /Create a vault/ }));
  const freshPassword = screen.getByLabelText("Master password");
  expect(freshPassword).toHaveValue("");
  expect(screen.getByLabelText("Confirm master password")).toHaveValue("");
  await user.type(freshPassword, "Fictional fresh secret");
  expect(bridge.calls).not.toContain("create_vault");
  expect(freshPassword).toHaveAttribute("type", "password");
});

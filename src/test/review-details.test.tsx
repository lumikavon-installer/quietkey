import { StrictMode } from "react";
import { act, fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { App } from "../App";
import { VaultSession } from "../session";
import { EntryDetails } from "../views/Entries";
import { fictionalPassword, FixtureBridge } from "./fixture";

async function openDeleteDialog() {
  const bridge = new FixtureBridge();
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
    await screen.findByRole("button", { name: /Fictional Mail reader/ }),
  );
  await user.click(await screen.findByRole("button", { name: "Delete entry" }));
  return { bridge, session };
}

describe("details review regressions", () => {
  it("hides a revealed password at its configured deadline and restarts on a new reveal", async () => {
    const bridge = new FixtureBridge();
    bridge.unlocked = true;
    const view = render(
      <StrictMode>
        <EntryDetails
          session={new VaultSession(bridge)}
          snapshot={bridge.snapshot}
          id="e1"
          onEdit={() => {}}
          onDeleted={() => {}}
        />
      </StrictMode>,
    );
    await screen.findByRole("button", { name: "Reveal password" });
    vi.useFakeTimers();
    try {
      fireEvent.click(screen.getByRole("button", { name: "Reveal password" }));
      act(() => vi.advanceTimersByTime(4999));
      expect(screen.getByText("FictionalEntryOnly!2026")).toBeInTheDocument();
      act(() => vi.advanceTimersByTime(1));
      expect(
        screen.queryByText("FictionalEntryOnly!2026"),
      ).not.toBeInTheDocument();
      fireEvent.click(screen.getByRole("button", { name: "Reveal password" }));
      act(() => vi.advanceTimersByTime(4000));
      fireEvent.click(screen.getByRole("button", { name: "Hide password" }));
      fireEvent.click(screen.getByRole("button", { name: "Reveal password" }));
      act(() => vi.advanceTimersByTime(1000));
      expect(screen.getByText("FictionalEntryOnly!2026")).toBeInTheDocument();
      act(() => vi.advanceTimersByTime(4000));
      expect(
        screen.queryByText("FictionalEntryOnly!2026"),
      ).not.toBeInTheDocument();
    } finally {
      view.unmount();
      vi.useRealTimers();
    }
  });

  it.each([
    { platform: "Control", ctrlKey: true, metaKey: false },
    { platform: "Command", ctrlKey: false, metaKey: true },
  ])(
    "locks with $platform+L while the delete confirmation has focus",
    async ({ ctrlKey, metaKey }) => {
      const { bridge, session } = await openDeleteDialog();
      expect(bridge.calls).not.toContain("delete_entry");
      expect(screen.getByRole("dialog")).toContainElement(
        document.activeElement as HTMLElement,
      );
      fireEvent.keyDown(document.activeElement!, {
        key: "l",
        ctrlKey,
        metaKey,
        bubbles: true,
      });
      expect(session.getState().phase).toBe("locked");
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
      expect(
        screen.queryByText("reader@example.invalid"),
      ).not.toBeInTheDocument();
    },
  );
});

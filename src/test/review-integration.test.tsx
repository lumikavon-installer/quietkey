import { StrictMode } from "react";
import { act, fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { App } from "../App";
import { VaultSession } from "../session";
import { fromDateInput, toDateInput } from "../ui";
import { Entries, EntryEditor } from "../views/Entries";
import { fictionalPassword, FixtureBridge } from "./fixture";

async function open(bridge = new FixtureBridge()) {
  const user = userEvent.setup();
  const session = new VaultSession(bridge);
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
  await screen.findByRole("heading", { name: /All entries/ });
  return { bridge, user, session };
}

describe("cross-page repair verification", () => {
  it("retries failed entry reads without leaving the page", async () => {
    const bridge = new FixtureBridge();
    bridge.hooks.set("get_entry", async () => {
      throw { code: "IO", message: "Fictional read failed" };
    });
    const { user } = await open(bridge);
    await user.click(
      screen.getByRole("button", { name: /Fictional Mail reader/ }),
    );
    await screen.findByText("Fictional read failed");
    bridge.hooks.delete("get_entry");
    await user.click(
      screen.getByRole("button", { name: "Retry opening entry" }),
    );
    await screen.findByRole("button", { name: "Reveal password" });
  });

  it("refreshes the welcome state if the vault is removed while locked", async () => {
    const bridge = new FixtureBridge();
    const user = userEvent.setup();
    render(
      <StrictMode>
        <App session={new VaultSession(bridge)} />
      </StrictMode>,
    );
    await user.type(
      await screen.findByLabelText("Master password"),
      fictionalPassword,
    );
    bridge.exists = false;
    bridge.hooks.set("unlock_vault", async () => {
      throw { code: "NOT_FOUND", message: "Fictional vault was removed" };
    });
    await user.click(screen.getByRole("button", { name: "Unlock vault" }));
    await screen.findByRole("heading", { name: "Keep what matters, close." });
    expect(bridge.calls).toContain("get_status");
  });

  it("validates entry UTF-8 limits without rejecting long valid ASCII titles", async () => {
    const bridge = new FixtureBridge();
    bridge.unlocked = true;
    render(
      <EntryEditor
        session={new VaultSession(bridge)}
        snapshot={bridge.snapshot}
        entry={null}
        onClose={() => {}}
      />,
    );
    const title = screen.getByLabelText("Title");
    fireEvent.change(title, { target: { value: "静".repeat(171) } });
    expect(screen.getByRole("button", { name: "Save entry" })).toBeDisabled();
    expect(screen.getByRole("alert")).toHaveTextContent("512 UTF-8 bytes");
    fireEvent.change(title, { target: { value: "a".repeat(300) } });
    expect(screen.getByRole("button", { name: "Save entry" })).toBeEnabled();
    fireEvent.change(screen.getByLabelText("Password"), {
      target: { value: "🔑".repeat(4097) },
    });
    expect(screen.getByRole("button", { name: "Save entry" })).toBeDisabled();
    expect(screen.getByRole("alert")).toHaveTextContent("16384 UTF-8 bytes");
  });

  it("preserves years below 100 and prevents saving expiry outside the native range", () => {
    const time = fromDateInput("0099-01-01")!;
    expect(new Date(time).getFullYear()).toBe(99);
    expect(toDateInput(time)).toBe("0099-01-01");
    const bridge = new FixtureBridge();
    bridge.unlocked = true;
    render(
      <EntryEditor
        session={new VaultSession(bridge)}
        snapshot={bridge.snapshot}
        entry={null}
        onClose={() => {}}
      />,
    );
    fireEvent.change(screen.getByLabelText("Title"), {
      target: { value: "Fictional dated entry" },
    });
    fireEvent.change(screen.getByLabelText("Expiry date"), {
      target: { value: "0099-01-01" },
    });
    expect(screen.getByRole("button", { name: "Save entry" })).toBeDisabled();
  });

  it("updates the expired filter when an entry expires while the page is open", async () => {
    vi.useFakeTimers();
    try {
      vi.setSystemTime(new Date("2026-06-01T12:00:00Z"));
      const bridge = new FixtureBridge();
      bridge.unlocked = true;
      bridge.snapshot.entries[0].expiresAt = Date.now() + 1000;
      render(
        <Entries
          session={new VaultSession(bridge)}
          snapshot={bridge.snapshot}
        />,
      );
      fireEvent.change(screen.getByLabelText("Filter entries"), {
        target: { value: "expired" },
      });
      expect(
        screen.queryByRole("button", { name: /Fictional Mail reader/ }),
      ).not.toBeInTheDocument();
      await act(async () => {
        vi.advanceTimersByTime(1001);
      });
      expect(
        screen.getByRole("button", { name: /Fictional Mail reader/ }),
      ).toBeInTheDocument();
    } finally {
      vi.useRealTimers();
    }
  });
});

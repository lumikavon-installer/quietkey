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
import type { CommandMap, Snapshot } from "../types";
import { EntryEditor } from "../views/Entries";
import { deferred, fictionalPassword, FixtureBridge } from "./fixture";

async function openWorkspace() {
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
  await screen.findByRole("heading", { name: /All entries/ });
  return { bridge, session, user };
}

function openEditor() {
  const bridge = new FixtureBridge();
  bridge.unlocked = true;
  const session = new VaultSession(bridge);
  let closed = 0;
  render(
    <StrictMode>
      <EntryEditor
        session={session}
        snapshot={bridge.snapshot}
        entry={null}
        onClose={() => {
          closed++;
        }}
      />
    </StrictMode>,
  );
  return { bridge, user: userEvent.setup(), closes: () => closed };
}

describe("independent editor page review", () => {
  it("preserves every draft field, local end-of-day expiry, and new-entry identity on save", async () => {
    const { bridge, user, closes } = openEditor();
    let request: CommandMap["save_entry"]["request"] | undefined;
    bridge.hooks.set("save_entry", async (value) => {
      request = value as CommandMap["save_entry"]["request"];
      return { ...bridge.snapshot, revision: 2 };
    });
    await user.type(screen.getByLabelText("Title"), "Fictional review entry");
    await user.type(screen.getByLabelText("Username"), "fictional-user");
    await user.type(screen.getByLabelText("Password"), " fictional secret ");
    await user.type(
      screen.getByLabelText("Website"),
      "https://example.invalid",
    );
    await user.type(screen.getByLabelText("Notes"), "Fictional note");
    await user.selectOptions(screen.getByLabelText("Group"), "g1");
    await user.click(screen.getByLabelText("Keep in favorites"));
    fireEvent.change(screen.getByLabelText("Expiry date"), {
      target: { value: "2028-02-29" },
    });
    await user.click(screen.getByRole("button", { name: "Save entry" }));
    expect(request).toEqual({
      revision: 1,
      entry: {
        id: "",
        title: "Fictional review entry",
        username: "fictional-user",
        password: " fictional secret ",
        url: "https://example.invalid",
        notes: "Fictional note",
        groupId: "g1",
        favorite: true,
        expiresAt: new Date(2028, 1, 29, 23, 59, 59, 999).getTime(),
      },
    });
    expect(closes()).toBe(1);
  });

  it("can retry native password generation after failure and saves the returned secret", async () => {
    const { bridge, user } = openEditor();
    let attempt = 0;
    bridge.hooks.set("generate_password", async (value) => {
      expect(value).toEqual({
        length: 12,
        uppercase: true,
        lowercase: true,
        digits: true,
        symbols: true,
        excludeAmbiguous: true,
      });
      if (++attempt === 1)
        throw {
          code: "UNAVAILABLE",
          message: "Fictional generator unavailable",
        };
      return "FictionalGeneratedReviewOnly!";
    });
    await user.type(
      screen.getByLabelText("Title"),
      "Fictional generated entry",
    );
    await user.type(
      screen.getByLabelText("Password"),
      "original fictional secret",
    );
    const generate = screen.getByRole("button", {
      name: "Generate a strong password",
    });
    await user.click(generate);
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Fictional generator unavailable",
    );
    expect(screen.getByLabelText("Password")).toHaveValue(
      "original fictional secret",
    );
    await user.click(generate);
    await waitFor(() =>
      expect(screen.getByLabelText("Password")).toHaveValue(
        "FictionalGeneratedReviewOnly!",
      ),
    );
    await user.click(screen.getByRole("button", { name: "Save entry" }));
    expect(Array.from(bridge.passwords.values())).toContain(
      "FictionalGeneratedReviewOnly!",
    );
  });

  it("blocks duplicate saves and all dismissal paths while save is pending", async () => {
    const { bridge, user, closes } = openEditor();
    const pending = deferred<Snapshot>();
    bridge.hooks.set("save_entry", () => pending.promise);
    await user.type(screen.getByLabelText("Title"), "Fictional pending entry");
    await user.click(screen.getByRole("button", { name: "Save entry" }));
    expect(screen.getByRole("button", { name: "Cancel" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Close dialog" })).toBeDisabled();
    fireEvent.keyDown(screen.getByRole("dialog"), { key: "Escape" });
    fireEvent.mouseDown(screen.getByRole("dialog").parentElement!);
    fireEvent.submit(screen.getByLabelText("Title").closest("form")!);
    expect(closes()).toBe(0);
    expect(
      bridge.calls.filter((command) => command === "save_entry"),
    ).toHaveLength(1);
    await act(async () => pending.resolve({ ...bridge.snapshot, revision: 2 }));
    expect(closes()).toBe(1);
  });

  it("cancels without saving and returns focus to the editor opener", async () => {
    const { bridge, user } = await openWorkspace();
    const opener = screen.getByRole("button", { name: "＋ New entry" });
    await user.click(opener);
    await user.type(
      screen.getByLabelText("Title"),
      "Fictional abandoned draft",
    );
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(bridge.calls).not.toContain("save_entry");
    expect(opener).toHaveFocus();
  });

  it.each(["Control", "Meta"])(
    "honors the documented %s+L lock shortcut while a secret is visible in the editor",
    async (modifier) => {
      const { user } = await openWorkspace();
      await user.click(screen.getByRole("button", { name: "＋ New entry" }));
      await user.type(
        screen.getByLabelText("Password"),
        "FictionalVisibleReviewOnly!",
      );
      await user.click(
        screen.getByRole("button", { name: "Show entry password" }),
      );
      await user.keyboard(`{${modifier}>}l{/${modifier}}`);
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
      expect(
        screen.getByRole("heading", { name: "Welcome back." }),
      ).toBeInTheDocument();
    },
  );

  it("creates a new entry in the group from which New entry was opened", async () => {
    const { bridge, user } = await openWorkspace();
    await user.click(screen.getByRole("button", { name: "Groups" }));
    await user.click(screen.getByRole("button", { name: "Personal" }));
    await user.click(screen.getByRole("button", { name: "＋ New entry" }));
    await user.type(
      screen.getByLabelText("Title"),
      "Fictional grouped review entry",
    );
    await user.click(screen.getByRole("button", { name: "Save entry" }));
    expect(
      bridge.snapshot.entries.find(
        (entry) => entry.title === "Fictional grouped review entry",
      )?.groupId,
    ).toBe("g1");
  });
});

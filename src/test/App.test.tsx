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
import { describe, expect, it, vi } from "vitest";
import { App } from "../App";
import { VaultSession } from "../session";
import type { Entry, ImportCommit, ImportPreview, Snapshot } from "../types";
import {
  deferred,
  fictionalPassword,
  FixtureBridge,
  makeSnapshot,
} from "./fixture";
async function mount(bridge = new FixtureBridge()) {
  const session = new VaultSession(bridge);
  render(
    <StrictMode>
      <App session={session} />
    </StrictMode>,
  );
  await screen.findByRole("heading", {
    name: bridge.exists ? "Welcome back." : "Keep what matters, close.",
  });
  return { bridge, session, user: userEvent.setup() };
}
async function open(bridge = new FixtureBridge()) {
  const ctx = await mount(bridge);
  await ctx.user.type(
    screen.getByLabelText("Master password"),
    fictionalPassword,
  );
  await ctx.user.click(screen.getByRole("button", { name: "Unlock vault" }));
  await screen.findByRole("heading", { name: /All entries/ });
  return ctx;
}
async function importXml(bridge: FixtureBridge) {
  const ctx = await open(bridge);
  await ctx.user.click(screen.getByRole("button", { name: "Import" }));
  await ctx.user.selectOptions(screen.getByLabelText("File format"), "xml");
  await ctx.user.click(
    screen.getByRole("button", { name: "Choose local file" }),
  );
  await screen.findByRole("heading", { name: "Review your import" });
  return ctx;
}
describe("recovered App, every render uses real-entrypoint StrictMode", () => {
  it("does not expose authentication when native event subscription fails", async () => {
    const bridge = new FixtureBridge();
    bridge.listen = async () => {
      throw { code: "UNAVAILABLE", message: "Native events unavailable." };
    };
    render(
      <StrictMode>
        <App session={new VaultSession(bridge)} />
      </StrictMode>,
    );
    await screen.findByRole("heading", {
      name: "We could not safely connect.",
    });
    expect(screen.queryByLabelText("Master password")).not.toBeInTheDocument();
    expect(bridge.calls).not.toContain("unlock_vault");
  });
  it("shows a desktop requirement in an ordinary production browser", () => {
    render(<App />);
    expect(
      screen.getByRole("heading", {
        name: "Your vault belongs on your device.",
      }),
    ).toBeInTheDocument();
    expect(screen.queryByLabelText("Master password")).not.toBeInTheDocument();
  });
  it("creates a vault without trimming Unicode master passwords", async () => {
    const bridge = new FixtureBridge();
    bridge.exists = false;
    const { user } = await mount(bridge);
    await user.click(screen.getByRole("button", { name: /Create a vault/ }));
    const password = "  🔑🔑🔑🔑🔑🔑🔑🔑🔑🔑";
    expect(Array.from(password)).toHaveLength(12);
    await user.type(screen.getByLabelText("Master password"), password);
    await user.type(screen.getByLabelText("Confirm master password"), password);
    await user.click(
      screen.getByRole("button", { name: "Create encrypted vault" }),
    );
    await screen.findByRole("heading", { name: /All entries/ });
    expect(bridge.snapshot.entries).toHaveLength(0);
  });
  it("rejects twelve UTF-16 units that are only six codepoints", async () => {
    const bridge = new FixtureBridge();
    bridge.exists = false;
    const { user } = await mount(bridge);
    await user.click(screen.getByRole("button", { name: /Create a vault/ }));
    await user.type(screen.getByLabelText("Master password"), "🔑🔑🔑🔑🔑🔑");
    await user.type(
      screen.getByLabelText("Confirm master password"),
      "🔑🔑🔑🔑🔑🔑",
    );
    expect(
      screen.getByRole("button", { name: "Create encrypted vault" }),
    ).toBeDisabled();
  });
  it("shows wrong-password error and permits a corrected retry", async () => {
    const { user } = await mount();
    await user.type(
      screen.getByLabelText("Master password"),
      "Fictional wrong password",
    );
    await user.click(screen.getByRole("button", { name: "Unlock vault" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("incorrect");
    await user.clear(screen.getByLabelText("Master password"));
    await user.type(
      screen.getByLabelText("Master password"),
      fictionalPassword,
    );
    await user.click(screen.getByRole("button", { name: "Unlock vault" }));
    await screen.findByRole("heading", { name: /All entries/ });
  });
  it("loads details under StrictMode and masks then reveals the fictional password", async () => {
    const { user } = await open();
    await user.click(
      screen.getByRole("button", { name: /Fictional Mail reader/ }),
    );
    await screen.findByRole("button", { name: "Reveal password" });
    expect(
      screen.queryByText("FictionalEntryOnly!2026"),
    ).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Reveal password" }));
    expect(screen.getByText("FictionalEntryOnly!2026")).toBeInTheDocument();
  });
  it("loads security under StrictMode without first selecting an entry", async () => {
    const { user } = await open();
    await user.click(screen.getByRole("button", { name: "Security check" }));
    await screen.findByRole("button", { name: /1 Weak passwords/ });
    expect(screen.queryByText("Checking your vault…")).not.toBeInTheDocument();
  });
  it("creates, edits, favorites and deletes through typed commands", async () => {
    const { user, bridge } = await open();
    await user.click(screen.getByRole("button", { name: "＋ New entry" }));
    await user.type(screen.getByLabelText("Title"), "Fictional journey");
    await user.type(screen.getByLabelText("Password"), "FictionalJourneyOnly!");
    await user.click(screen.getByRole("button", { name: "Save entry" }));
    await screen.findByRole("button", { name: /Fictional journey/ });
    await user.click(screen.getByRole("button", { name: /Fictional journey/ }));
    await user.click(await screen.findByRole("button", { name: "Edit entry" }));
    await user.clear(screen.getByLabelText("Title"));
    await user.type(screen.getByLabelText("Title"), "Fictional edited");
    await user.click(screen.getByLabelText("Keep in favorites"));
    await user.click(screen.getByRole("button", { name: "Save entry" }));
    await screen.findByRole("heading", { name: "Fictional edited" });
    await user.click(screen.getByRole("button", { name: "Delete entry" }));
    await user.click(
      screen.getByRole("button", { name: "Delete permanently" }),
    );
    await waitFor(() =>
      expect(
        screen.queryByRole("heading", { name: "Fictional edited" }),
      ).not.toBeInTheDocument(),
    );
    expect(bridge.snapshot.entries).toHaveLength(1);
    expect(bridge.calls.filter((c) => c === "save_entry")).toHaveLength(2);
    expect(bridge.calls).toContain("delete_entry");
  }, 15000);
  it("does not drop a pending detail when a mutation changes revision", async () => {
    const bridge = new FixtureBridge();
    const pending = deferred<Entry>();
    let reads = 0;
    bridge.hooks.set("get_entry", async () => {
      reads++;
      return reads <= 2 ? pending.promise : bridge.fullEntry();
    });
    const { user, session } = await open(bridge);
    await user.click(
      screen.getByRole("button", { name: /Fictional Mail reader/ }),
    );
    await screen.findByText("Opening entry…");
    await act(async () => {
      await session.mutate("save_entry", {
        entry: {
          id: "",
          title: "Concurrent fictional entry",
          username: "",
          password: "",
          url: "",
          notes: "",
          groupId: null,
          favorite: false,
          expiresAt: null,
        },
        revision: bridge.snapshot.revision,
      });
    });
    await screen.findByRole("button", { name: "Reveal password" });
    await act(async () => pending.resolve(bridge.fullEntry()));
    expect(
      screen.getByRole("button", { name: "Reveal password" }),
    ).toBeInTheDocument();
    expect(screen.queryByText("Opening entry…")).not.toBeInTheDocument();
  });
  it("busy destructive dialog cannot be dismissed by Escape bubbling to the vault", async () => {
    const { user, bridge } = await open();
    await user.click(
      screen.getByRole("button", { name: /Fictional Mail reader/ }),
    );
    await user.click(
      await screen.findByRole("button", { name: "Delete entry" }),
    );
    const pending = deferred<Snapshot>();
    bridge.hooks.set("delete_entry", () => pending.promise);
    await user.click(
      screen.getByRole("button", { name: "Delete permanently" }),
    );
    fireEvent.keyDown(screen.getByRole("dialog"), {
      key: "Escape",
      bubbles: true,
    });
    expect(
      screen.getByRole("dialog", { name: "Delete this entry?" }),
    ).toBeInTheDocument();
    await act(async () =>
      pending.resolve({ ...bridge.snapshot, entries: [], revision: 2 }),
    );
  });
  it("lock immediately clears revealed secret, editor and metadata", async () => {
    const { user, bridge } = await open();
    await user.click(
      screen.getByRole("button", { name: /Fictional Mail reader/ }),
    );
    await user.click(
      await screen.findByRole("button", { name: "Reveal password" }),
    );
    expect(screen.getByText("FictionalEntryOnly!2026")).toBeInTheDocument();
    await act(async () => bridge.emit("vault-locked", { reason: "idle" }));
    expect(
      screen.queryByText("FictionalEntryOnly!2026"),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByText("reader@example.invalid"),
    ).not.toBeInTheDocument();
    expect(
      screen.getByRole("heading", { name: "Welcome back." }),
    ).toBeInTheDocument();
  });
  it("does not send record_activity from synthetic DOM events", async () => {
    const { bridge } = await open();
    fireEvent.pointerDown(document.body);
    fireEvent.keyDown(window, { key: "a" });
    expect(bridge.calls).not.toContain("record_activity");
  });
  it("adds and deletes a group while retaining entries as ungrouped", async () => {
    const { user, bridge } = await open();
    await user.click(screen.getByRole("button", { name: "Groups" }));
    await user.click(screen.getByRole("button", { name: "Delete group" }));
    expect(screen.getByRole("dialog")).toHaveTextContent(
      "Its entries will be kept and moved to Ungrouped",
    );
    await user.click(
      screen.getByRole("button", { name: "Delete group, keep entries" }),
    );
    await waitFor(() => expect(bridge.snapshot.groups).toHaveLength(0));
    expect(bridge.snapshot.entries[0].groupId).toBeNull();
    await user.click(screen.getByRole("button", { name: "＋ New group" }));
    await user.type(screen.getByLabelText("Group name"), "Fictional / Travel");
    await user.click(screen.getByRole("button", { name: "Save group" }));
    expect(
      await screen.findByRole("button", { name: "Fictional / Travel" }),
    ).toBeInTheDocument();
  });
  it("generator uses native generation/copy and clears on lock", async () => {
    const { user, bridge } = await open();
    await user.click(
      screen.getByRole("button", { name: "Password generator" }),
    );
    await user.click(screen.getByRole("button", { name: "Generate password" }));
    expect(
      await screen.findByText("FictionalGeneratedOnly!2026"),
    ).toBeInTheDocument();
    await user.click(
      screen.getByRole("button", { name: "Copy generated password" }),
    );
    expect(bridge.calls).toContain("copy_generated");
    await act(async () => bridge.emit("vault-locked", { reason: "manual" }));
    expect(
      screen.queryByText("FictionalGeneratedOnly!2026"),
    ).not.toBeInTheDocument();
  });
  it("restores a missing vault directly without creating a throwaway vault", async () => {
    const bridge = new FixtureBridge();
    bridge.exists = false;
    const { user } = await mount(bridge);
    await user.click(
      screen.getByRole("button", { name: "Restore from an encrypted backup" }),
    );
    await user.click(
      screen.getByRole("button", { name: "Choose encrypted backup" }),
    );
    await user.type(
      await screen.findByLabelText("Backup master password"),
      fictionalPassword,
    );
    await user.click(
      screen.getByLabelText("I understand this replaces the current vault."),
    );
    await user.click(screen.getByRole("button", { name: "Restore vault" }));
    await screen.findByRole("heading", { name: /All entries/ });
    expect(bridge.calls).not.toContain("create_vault");
  });
  it("retains backup selection after wrong password and allows retry", async () => {
    const { user, bridge } = await mount();
    await user.click(
      screen.getByRole("button", { name: "Restore from an encrypted backup" }),
    );
    await user.click(
      screen.getByRole("button", { name: "Choose encrypted backup" }),
    );
    await user.type(
      await screen.findByLabelText("Backup master password"),
      "Fictional wrong",
    );
    await user.click(
      screen.getByLabelText("I understand this replaces the current vault."),
    );
    await user.click(screen.getByRole("button", { name: "Restore vault" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("incorrect");
    await user.clear(screen.getByLabelText("Backup master password"));
    await user.type(
      screen.getByLabelText("Backup master password"),
      fictionalPassword,
    );
    await user.click(screen.getByRole("button", { name: "Restore vault" }));
    await screen.findByRole("heading", { name: /All entries/ });
    expect(
      bridge.calls.filter((c) => c === "choose_restore_file"),
    ).toHaveLength(1);
  });
  it("backup failure leaves workspace visible with an honest error", async () => {
    const bridge = new FixtureBridge();
    bridge.hooks.set("backup_vault", async () => {
      throw {
        code: "BACKUP_UNCERTAIN",
        message: "Backup may already exist; current vault is unchanged.",
      };
    });
    const { user } = await open(bridge);
    await user.click(screen.getByRole("button", { name: "Backups" }));
    await user.click(
      screen.getByRole("button", { name: "Create encrypted backup" }),
    );
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "current vault is unchanged",
    );
    expect(
      screen.getByRole("heading", { name: "Keep a safe copy." }),
    ).toBeInTheDocument();
  });
  it("shows native warnings accessibly after lock", async () => {
    const { bridge } = await open();
    await act(async () => {
      bridge.emit("vault-locked", { reason: "idle" });
      bridge.emit("vault-warning", "Fictional disk durability warning");
    });
    expect(screen.getByRole("alert")).toHaveTextContent(
      "Fictional disk durability warning",
    );
    expect(
      screen.getByRole("heading", { name: "Welcome back." }),
    ).toBeInTheDocument();
  });
  it("Ctrl K cannot steal focus from an open entry editor", async () => {
    const { user } = await open();
    await user.click(screen.getByRole("button", { name: "＋ New entry" }));
    const title = screen.getByLabelText("Title");
    await user.click(title);
    await user.keyboard("{Control>}k{/Control}");
    expect(title).toHaveFocus();
    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });
  it("cancels only its own late preview token after navigating away", async () => {
    const bridge = new FixtureBridge(),
      pending = deferred<ImportPreview>();
    bridge.hooks.set("preview_import", () => pending.promise);
    const { user } = await open(bridge);
    await user.click(screen.getByRole("button", { name: "Import" }));
    await user.click(screen.getByRole("button", { name: "Choose local file" }));
    await user.click(screen.getByRole("button", { name: "Help & about" }));
    await act(async () => pending.resolve(bridge.preview));
    expect(
      screen.queryByRole("heading", { name: "Review your import" }),
    ).not.toBeInTheDocument();
    expect(bridge.calls).toContain("cancel_import");
    expect(
      screen.getByRole("heading", { name: "Make yourself at home." }),
    ).toBeInTheDocument();
  });
  it("pins an editor revision so a concurrent mutation cannot silently overwrite stale fields", async () => {
    const { user, session, bridge } = await open();
    await user.click(
      screen.getByRole("button", { name: /Fictional Mail reader/ }),
    );
    await user.click(await screen.findByRole("button", { name: "Edit entry" }));
    await act(async () => {
      await session.mutate("save_group", {
        group: { id: "", name: "Fictional concurrent group" },
        revision: 1,
      });
    });
    await user.clear(screen.getByLabelText("Title"));
    await user.type(screen.getByLabelText("Title"), "Stale fictional edit");
    await user.click(screen.getByRole("button", { name: "Save entry" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("vault changed");
    expect(bridge.snapshot.entries[0].title).toBe("Fictional Mail");
    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });
  it("pins group rename revision across concurrent changes", async () => {
    const { user, session, bridge } = await open();
    await user.click(screen.getByRole("button", { name: "Groups" }));
    await user.click(screen.getByRole("button", { name: "Rename" }));
    await act(async () => {
      await session.mutate("save_group", {
        group: { id: "", name: "Fictional concurrent group" },
        revision: 1,
      });
    });
    await user.clear(screen.getByLabelText("Group name"));
    await user.type(screen.getByLabelText("Group name"), "Stale group");
    await user.click(screen.getByRole("button", { name: "Save group" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("vault changed");
    expect(bridge.snapshot.groups[0].name).toBe("Personal");
  });
  it("pins settings draft revision across concurrent changes", async () => {
    const { user, session, bridge } = await open();
    await user.click(screen.getByRole("button", { name: "Settings" }));
    await user.click(screen.getByRole("tab", { name: "Privacy & appearance" }));
    await act(async () => {
      await session.mutate("save_group", {
        group: { id: "", name: "Fictional concurrent group" },
        revision: 1,
      });
    });
    await user.clear(
      screen.getByLabelText("Auto-lock after inactivity (minutes)"),
    );
    await user.type(
      screen.getByLabelText("Auto-lock after inactivity (minutes)"),
      "10",
    );
    await user.click(screen.getByRole("button", { name: "Save settings" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("vault changed");
    expect(bridge.snapshot.settings.autoLockMinutes).toBe(5);
  });
  it("sends only mutable EntryDraft fields when favoriting or editing", async () => {
    const { user, bridge } = await open();
    const keys = [
      "id",
      "title",
      "username",
      "password",
      "url",
      "notes",
      "groupId",
      "favorite",
      "expiresAt",
    ].sort();
    await user.click(
      screen.getByRole("button", { name: /Fictional Mail reader/ }),
    );
    await user.click(
      await screen.findByRole("button", { name: "Add to favorites" }),
    );
    await screen.findByRole("button", { name: "Remove from favorites" });
    expect(bridge.lastEntryDraftKeys).toEqual(keys);
    await user.click(screen.getByRole("button", { name: "Edit entry" }));
    await user.click(screen.getByRole("button", { name: "Save entry" }));
    await waitFor(() =>
      expect(
        screen.queryByRole("dialog", { name: "Edit entry" }),
      ).not.toBeInTheDocument(),
    );
    expect(bridge.lastEntryDraftKeys).toEqual(keys);
  });
});
describe("group-only and ordinary imports", () => {
  it("explicitly confirms empty named groups and reports actual groupsAdded with no invented entries", async () => {
    const bridge = new FixtureBridge();
    bridge.preview = {
      ...bridge.preview,
      total: 0,
      valid: 0,
      groupCount: 2,
      validGroups: 2,
      newGroups: 2,
      samples: [],
      headers: [],
      suggestedMapping: null,
    };
    const { user } = await importXml(bridge);
    expect(
      within(
        screen.getByRole("group", { name: "Group import counts" }),
      ).getByText("New groups"),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        /New valid groups will be created, including empty groups/,
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Import groups" }),
    ).toBeDisabled();
    await user.click(screen.getByRole("checkbox"));
    await user.click(screen.getByRole("button", { name: "Import groups" }));
    expect(
      await screen.findByRole("heading", { name: "Your groups are ready." }),
    ).toBeInTheDocument();
    expect(
      screen.getByText("No entries were added or updated."),
    ).toBeInTheDocument();
    expect(screen.getByText("2 groups added")).toBeInTheDocument();
  });
  it.each([
    { label: "completely empty", raw: 0, valid: 0 },
    { label: "invalid whitespace-only groups", raw: 3, valid: 0 },
    { label: "existing groups only", raw: 2, valid: 2 },
  ])("rejects a no-op file with $label", async ({ raw, valid }) => {
    const bridge = new FixtureBridge();
    bridge.preview = {
      ...bridge.preview,
      total: 0,
      valid: 0,
      groupCount: raw,
      validGroups: valid,
      newGroups: 0,
      samples: [],
    };
    const { user } = await importXml(bridge);
    await user.click(screen.getByRole("checkbox"));
    expect(
      screen.getByRole("button", { name: "Import groups" }),
    ).toBeDisabled();
    expect(
      screen.getByText("There are no valid entries or new groups to import."),
    ).toBeInTheDocument();
    expect(bridge.calls).not.toContain("commit_import");
  });
  it("requires explicit CSV mapping before commit, then shows entry and group counts", async () => {
    const { user, bridge } = await open();
    await user.click(screen.getByRole("button", { name: "Import" }));
    await user.click(screen.getByRole("button", { name: "Choose local file" }));
    await screen.findByRole("heading", { name: "Review your import" });
    await user.click(screen.getByRole("checkbox"));
    expect(
      screen.getByRole("button", { name: "Import entries" }),
    ).toBeDisabled();
    await user.click(
      screen.getByRole("button", { name: "Apply column mapping" }),
    );
    await user.click(screen.getByRole("checkbox"));
    await user.click(screen.getByRole("button", { name: "Import entries" }));
    expect(
      await screen.findByText("1 added · 0 updated · 0 skipped"),
    ).toBeInTheDocument();
    expect(screen.getByText("1 group added")).toBeInTheDocument();
    expect(bridge.calls.filter((c) => c === "preview_import")).toHaveLength(2);
  });
  it("drops preview metadata arriving after lock", async () => {
    const bridge = new FixtureBridge(),
      pending = deferred<ImportPreview>();
    bridge.hooks.set("preview_import", () => pending.promise);
    const { user } = await open(bridge);
    await user.click(screen.getByRole("button", { name: "Import" }));
    await user.click(screen.getByRole("button", { name: "Choose local file" }));
    await act(async () => bridge.emit("vault-locked", { reason: "idle" }));
    await act(async () => pending.resolve(bridge.preview));
    expect(
      screen.queryByRole("heading", { name: "Review your import" }),
    ).not.toBeInTheDocument();
    expect(screen.queryByText("Fictional imported")).not.toBeInTheDocument();
  });
  it("drops a committed result after a later lock without reopening the workspace", async () => {
    const bridge = new FixtureBridge();
    bridge.preview = {
      ...bridge.preview,
      total: 0,
      valid: 0,
      newGroups: 2,
      samples: [],
    };
    const { user } = await importXml(bridge);
    const pending = deferred<ImportCommit>();
    bridge.hooks.set("commit_import", () => pending.promise);
    await user.click(screen.getByRole("checkbox"));
    await user.click(screen.getByRole("button", { name: "Import groups" }));
    await act(async () => bridge.emit("vault-locked", { reason: "idle" }));
    await act(async () =>
      pending.resolve({
        snapshot: makeSnapshot(),
        added: 0,
        updated: 0,
        skipped: 0,
        groupsAdded: 2,
      }),
    );
    expect(screen.queryByText("2 groups added")).not.toBeInTheDocument();
    expect(
      screen.getByRole("heading", { name: "Welcome back." }),
    ).toBeInTheDocument();
  });
});
describe("bounded lists and narrow navigation", () => {
  it("mounts at most 100 rows for a 50,000-entry vault and searches the final item", async () => {
    const bridge = new FixtureBridge();
    const base = bridge.snapshot.entries[0];
    bridge.snapshot.entries = Array.from({ length: 50000 }, (_, i) => ({
      ...base,
      id: `entry-${i}`,
      title: `Fictional item ${String(i).padStart(5, "0")}`,
    }));
    const { user } = await open(bridge);
    expect(
      within(screen.getByRole("region", { name: "Entries" })).getAllByRole(
        "row",
      ),
    ).toHaveLength(101);
    await user.type(
      screen.getByRole("textbox", { name: "Search entries" }),
      "49999",
    );
    expect(
      await screen.findByRole(
        "button",
        { name: /Fictional item 49999/ },
        { timeout: 5000 },
      ),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: /Fictional item 00000/ }),
    ).not.toBeInTheDocument();
  }, 20000);
  it("makes closed mobile sidebar inert, traps keyboard focus and restores menu focus", async () => {
    vi.mocked(window.matchMedia).mockImplementation((query) => ({
      matches: true,
      media: query,
      onchange: null,
      addListener: vi.fn(),
      removeListener: vi.fn(),
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
      dispatchEvent: vi.fn(),
    }));
    const { user } = await open();
    const nav = document.getElementById("vault-navigation")!;
    expect(nav).toHaveAttribute("inert");
    const opener = screen.getByRole("button", { name: "Open navigation" });
    await user.click(opener);
    expect(nav).not.toHaveAttribute("inert");
    expect(screen.getByRole("main")).toHaveAttribute("inert");
    const close = screen.getByRole("button", { name: "Close navigation" });
    expect(close).toHaveFocus();
    await user.keyboard("{Shift>}{Tab}{/Shift}");
    expect(screen.getByRole("button", { name: /Lock vault/ })).toHaveFocus();
    await user.keyboard("{Escape}");
    expect(nav).toHaveAttribute("inert");
    expect(opener).toHaveFocus();
    vi.mocked(window.matchMedia).mockImplementation((query) => ({
      matches: false,
      media: query,
      onchange: null,
      addListener: vi.fn(),
      removeListener: vi.fn(),
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
      dispatchEvent: vi.fn(),
    }));
  });
});

import { existsSync } from "node:fs";
import { basename, dirname } from "node:path";
import { StrictMode } from "react";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { App } from "../App";
import { VaultSession } from "../session";
import { createNativeAdapter } from "./native-bridge";
import type { NativeAdapter, PersistedReport } from "./native-bridge";
const master = "Fictional-Recovered-Rust-UI-Only!2026";
const wait = { timeout: 30000 };
let bridge: NativeAdapter, session: VaultSession, ownedRoot: string;
beforeEach(async () => {
  bridge = await createNativeAdapter();
  const status = await bridge.invoke("get_status", undefined);
  const vaultDirectory = dirname(status.vaultPath);
  expect(basename(vaultDirectory)).toBe("vault");
  ownedRoot = dirname(vaultDirectory);
  expect(basename(ownedRoot)).toMatch(/^quietkey-recovered-rtl-/);
  session = new VaultSession(bridge);
});
afterEach(async () => {
  cleanup();
  session?.dispose();
  await bridge?.close();
  if (ownedRoot) expect(existsSync(ownedRoot)).toBe(false);
});
async function create() {
  const user = userEvent.setup();
  render(
    <StrictMode>
      <App session={session} />
    </StrictMode>,
  );
  await screen.findByRole(
    "heading",
    { name: "Keep what matters, close." },
    wait,
  );
  await user.click(screen.getByRole("button", { name: /Create a vault/ }));
  await user.type(screen.getByLabelText("Master password"), master);
  await user.type(screen.getByLabelText("Confirm master password"), master);
  await user.click(
    screen.getByRole("button", { name: "Create encrypted vault" }),
  );
  await screen.findByRole("heading", { name: /All entries/ }, wait);
  return user;
}
function verify(
  report: Omit<PersistedReport, "backup">,
  entries: number,
  groups: number,
) {
  expect(report.entryCount).toBe(entries);
  expect(report.groupCount).toBe(groups);
  expect(report.snapshot.entries).toHaveLength(entries);
  expect(report.snapshot.groups).toHaveLength(groups);
  expect(report.validEncryptedEnvelope).toBe(true);
  expect(report.containsMasterPassword).toBe(false);
  expect(report.byteLength).toBeGreaterThan(100);
  for (const summary of report.snapshot.entries)
    expect(summary).not.toHaveProperty("password");
}
describe("React DOM through the recovered real Rust JSON stdio AppService adapter", () => {
  it("imports named empty XML groups, prevents a repeat no-op, and decrypts live plus encrypted backup in fresh services", async () => {
    const user = await create();
    await bridge.testCommand("test_select_fixture", {
      fixture: "empty_groups_xml",
    });
    await user.click(screen.getByRole("button", { name: "Import" }));
    await user.selectOptions(screen.getByLabelText("File format"), "xml");
    await user.click(screen.getByRole("button", { name: "Choose local file" }));
    await screen.findByRole("heading", { name: "Review your import" }, wait);
    expect(
      screen.getByText(
        "No entry rows in this file. Named groups can still be imported.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Import groups" }),
    ).toBeDisabled();
    await user.click(screen.getByRole("checkbox"));
    await user.click(screen.getByRole("button", { name: "Import groups" }));
    await screen.findByRole(
      "heading",
      { name: "Your groups are ready." },
      wait,
    );
    expect(
      screen.getByText("No entries were added or updated."),
    ).toBeInTheDocument();
    expect(screen.getByText("2 groups added")).toBeInTheDocument();
    expect(session.getState().snapshot!.entries).toHaveLength(0);
    expect(session.getState().snapshot!.groups.map((g) => g.name)).toEqual(
      expect.arrayContaining([
        "Fictional archive",
        "Fictional archive/Empty shelf",
      ]),
    );
    await user.click(
      screen.getByRole("button", { name: "Import another file" }),
    );
    await user.click(screen.getByRole("button", { name: "Choose local file" }));
    await screen.findByRole("heading", { name: "Review your import" }, wait);
    await user.click(screen.getByRole("checkbox"));
    expect(
      screen.getByRole("button", { name: "Import groups" }),
    ).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "Backups" }));
    await user.click(
      screen.getByRole("button", { name: "Create encrypted backup" }),
    );
    await screen.findByText(/Backup saved at/, {}, wait);
    const report = await bridge.testCommand<PersistedReport>(
      "test_verify_persisted",
      { masterPassword: master },
    );
    verify(report, 0, 2);
    expect(report.backup).not.toBeNull();
    verify(report.backup!, 0, 2);
    await user.click(screen.getByRole("button", { name: /Lock vault/ }));
    await screen.findByRole("heading", { name: "Welcome back." }, wait);
    expect((await bridge.invoke("get_status", undefined)).unlocked).toBe(false);
    await user.type(screen.getByLabelText("Master password"), master);
    await user.click(screen.getByRole("button", { name: "Unlock vault" }));
    await screen.findByRole("heading", { name: /All entries/ }, wait);
    expect(session.getState().snapshot!.groups).toHaveLength(2);
  });
  it("maps and imports real CSV, creates/edits/deletes a fictional entry, then reload-locks and reads actual persisted secrets", async () => {
    const user = await create();
    await bridge.testCommand("test_select_fixture", { fixture: "sample_csv" });
    await user.click(screen.getByRole("button", { name: "Import" }));
    await user.click(screen.getByRole("button", { name: "Choose local file" }));
    await screen.findByRole("heading", { name: "Review your import" }, wait);
    await user.click(
      screen.getByRole("button", { name: "Apply column mapping" }),
    );
    await waitFor(
      () =>
        expect(
          screen.getByRole("button", { name: "Apply column mapping" }),
        ).not.toBeDisabled(),
      wait,
    );
    await user.click(screen.getByRole("checkbox"));
    await user.click(screen.getByRole("button", { name: "Import entries" }));
    await screen.findByText("3 added · 0 updated · 0 skipped", {}, wait);
    expect(screen.getByText("3 groups added")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /All entries/ }));
    await user.click(screen.getByRole("button", { name: "＋ New entry" }));
    await user.type(screen.getByLabelText("Title"), "Fictional native CRUD");
    await user.type(
      screen.getByLabelText("Password"),
      "FictionalCrudOnly!2026",
    );
    await user.click(screen.getByRole("button", { name: "Save entry" }));
    await screen.findByRole("button", { name: /Fictional native CRUD/ }, wait);
    await user.click(
      screen.getByRole("button", { name: /Fictional native CRUD/ }),
    );
    await user.click(
      await screen.findByRole("button", { name: "Edit entry" }, wait),
    );
    await user.clear(screen.getByLabelText("Title"));
    await user.type(screen.getByLabelText("Title"), "Fictional native edited");
    await user.click(screen.getByRole("button", { name: "Save entry" }));
    await screen.findByRole(
      "heading",
      { name: "Fictional native edited" },
      wait,
    );
    await user.click(screen.getByRole("button", { name: "Delete entry" }));
    await user.click(
      screen.getByRole("button", { name: "Delete permanently" }),
    );
    await waitFor(
      () => expect(session.getState().snapshot!.entries).toHaveLength(3),
      wait,
    );
    expect(bridge.commands.filter((c) => c === "save_entry")).toHaveLength(2);
    expect(bridge.commands.filter((c) => c === "delete_entry")).toHaveLength(1);
    const report = await bridge.testCommand<PersistedReport>(
      "test_verify_persisted",
      { masterPassword: master },
    );
    verify(report, 3, 3);
    expect(report.snapshot.entries.map((e) => e.title)).toEqual(
      expect.arrayContaining([
        "Fictional Mail",
        "Fictional Forum",
        "Fictional, quoted title",
      ]),
    );
    cleanup();
    session.dispose();
    session = new VaultSession(bridge);
    render(
      <StrictMode>
        <App session={session} />
      </StrictMode>,
    );
    await screen.findByRole("heading", { name: "Welcome back." }, wait);
    expect((await bridge.invoke("get_status", undefined)).unlocked).toBe(false);
    expect(
      screen.queryByText("sample@example.invalid"),
    ).not.toBeInTheDocument();
    await user.type(screen.getByLabelText("Master password"), master);
    await user.click(screen.getByRole("button", { name: "Unlock vault" }));
    await screen.findByRole("heading", { name: /All entries/ }, wait);
    await user.click(
      screen.getByRole("button", { name: /Fictional Mail sample/ }),
    );
    await user.click(
      await screen.findByRole("button", { name: "Reveal password" }, wait),
    );
    expect(screen.getByText("fictional-sample-mail-7!Q")).toBeInTheDocument();
    await act(async () => session.lock());
    expect(
      screen.queryByText("fictional-sample-mail-7!Q"),
    ).not.toBeInTheDocument();
  });
});

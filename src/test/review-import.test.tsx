import { StrictMode } from "react";
import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "../App";
import { VaultSession } from "../session";
import type {
  CommandMap,
  CsvMapping,
  ImportPreview,
  SelectedFile,
} from "../types";
import { deferred, fictionalPassword, FixtureBridge } from "./fixture";

async function openImport(bridge = new FixtureBridge(), format = "csv") {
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
  await user.click(screen.getByRole("button", { name: "Unlock vault" }));
  await user.click(await screen.findByRole("button", { name: "Import" }));
  await user.selectOptions(screen.getByLabelText("File format"), format);
  return { user, bridge };
}

async function chooseAndReview(bridge = new FixtureBridge(), format = "xml") {
  const ctx = await openImport(bridge, format);
  await ctx.user.click(
    screen.getByRole("button", { name: "Choose local file" }),
  );
  await screen.findByRole("heading", { name: "Review your import" });
  return ctx;
}

describe("import page independent review", () => {
  it("requires fresh review when duplicate policy changes to replacement", async () => {
    const { user, bridge } = await chooseAndReview();
    await user.click(screen.getByRole("checkbox"));
    expect(
      screen.getByRole("button", { name: "Import entries" }),
    ).toBeEnabled();
    await user.selectOptions(
      screen.getByLabelText("When an entry already exists"),
      "overwrite",
    );
    expect(
      screen.getByText(/Matching existing entries will be replaced/),
    ).toBeInTheDocument();
    expect(screen.getByRole("checkbox")).not.toBeChecked();
    expect(
      screen.getByRole("button", { name: "Import entries" }),
    ).toBeDisabled();
    expect(bridge.calls).not.toContain("commit_import");
  });

  it("requires an explicit title column when native suggestedMapping.title is null", async () => {
    const bridge = new FixtureBridge();
    // The native CsvMapping contract is Option<usize>; unknown title aliases serialize as null.
    const nativeMapping = JSON.parse(
      '{"title":null,"username":null,"password":1,"url":null,"notes":null,"group":null,"expiresAt":null}',
    ) as CsvMapping;
    bridge.preview = {
      ...bridge.preview,
      total: 1,
      valid: 0,
      newGroups: 0,
      headers: ["Custom label", "Password"],
      suggestedMapping: nativeMapping,
      samples: [],
      issues: [
        {
          row: 0,
          message:
            "Choose the title column and confirm the field mapping before importing.",
        },
      ],
    };
    const { user } = await chooseAndReview(bridge, "csv");
    expect(screen.getByLabelText("Title column")).toHaveValue("");
    expect(
      screen.getByRole("button", { name: "Apply column mapping" }),
    ).toBeDisabled();
    await user.selectOptions(screen.getByLabelText("Title column"), "0");
    expect(
      screen.getByRole("button", { name: "Apply column mapping" }),
    ).toBeEnabled();
  });

  it("allows choosing again after the native file dialog is cancelled", async () => {
    const bridge = new FixtureBridge();
    bridge.hooks.set("choose_import_file", async () => null);
    const { user } = await openImport(bridge);
    await user.click(screen.getByRole("button", { name: "Choose local file" }));
    expect(
      screen.getByRole("button", { name: "Choose local file" }),
    ).toBeEnabled();
    expect(
      screen.queryByRole("heading", { name: "Review your import" }),
    ).not.toBeInTheDocument();
    expect(bridge.calls).not.toContain("preview_import");
    bridge.hooks.delete("choose_import_file");
    await user.click(screen.getByRole("button", { name: "Choose local file" }));
    await screen.findByRole("heading", { name: "Review your import" });
  });

  it("retries KDBX with the corrected password and clears it after preview succeeds", async () => {
    const bridge = new FixtureBridge();
    const requests: CommandMap["preview_import"]["request"][] = [];
    bridge.hooks.set("preview_import", async (value) => {
      const request = value as CommandMap["preview_import"]["request"];
      requests.push(request);
      if (request.sourcePassword !== "Fictional corrected password")
        throw {
          code: "IMPORT_AUTHENTICATION",
          message:
            "The password/key is incorrect or KDBX authentication failed.",
        };
      return bridge.preview;
    });
    const { user } = await openImport(bridge, "kdbx");
    await user.type(
      screen.getByLabelText("Source database password"),
      "Fictional wrong password",
    );
    await user.click(screen.getByRole("button", { name: "Choose local file" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "authentication failed",
    );
    await user.clear(screen.getByLabelText("Source database password"));
    await user.type(
      screen.getByLabelText("Source database password"),
      "Fictional corrected password",
    );
    await user.click(screen.getByRole("button", { name: "Retry preview" }));
    await screen.findByRole("heading", { name: "Review your import" });
    expect(requests.map((request) => request.sourcePassword)).toEqual([
      "Fictional wrong password",
      "Fictional corrected password",
    ]);
    expect(requests.every((request) => request.format === "kdbx")).toBe(true);
    expect(screen.getByLabelText("Source database password")).toHaveValue("");
  });

  it("invalidates CSV confirmation after a mapping edit and sends the chosen mapping", async () => {
    const { user, bridge } = await chooseAndReview(new FixtureBridge(), "csv");
    const requests: CommandMap["preview_import"]["request"][] = [];
    bridge.hooks.set("preview_import", async (value) => {
      requests.push(value as CommandMap["preview_import"]["request"]);
      return bridge.preview;
    });
    await user.click(
      screen.getByRole("button", { name: "Apply column mapping" }),
    );
    await user.click(screen.getByRole("checkbox"));
    expect(
      screen.getByRole("button", { name: "Import entries" }),
    ).toBeEnabled();
    await user.selectOptions(screen.getByLabelText("Username column"), "");
    expect(screen.getByRole("checkbox")).not.toBeChecked();
    await user.click(screen.getByRole("checkbox"));
    expect(
      screen.getByRole("button", { name: "Import entries" }),
    ).toBeDisabled();
    await user.click(
      screen.getByRole("button", { name: "Apply column mapping" }),
    );
    expect(requests.at(-1)?.mapping?.username).toBeNull();
    expect(screen.getByRole("checkbox")).not.toBeChecked();
  });

  it("can start over after an expired preview without submitting it again", async () => {
    const { user, bridge } = await chooseAndReview();
    bridge.hooks.set("commit_import", async () => {
      throw { code: "CANCELLED", message: "Import preview expired." };
    });
    const cancelled: unknown[] = [];
    bridge.hooks.set("cancel_import", async (request) => {
      cancelled.push(request);
      return null;
    });
    await user.click(screen.getByRole("checkbox"));
    await user.click(screen.getByRole("button", { name: "Import entries" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "selection expired",
    );
    expect(
      screen.queryByRole("heading", { name: "Your entries are home." }),
    ).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Start over" }));
    expect(cancelled).toContainEqual({ token: "preview-fictional" });
    expect(
      screen.getByRole("button", { name: "Choose local file" }),
    ).toBeEnabled();
    expect(
      screen.queryByRole("heading", { name: "Review your import" }),
    ).not.toBeInTheDocument();
    expect(
      bridge.calls.filter((command) => command === "commit_import"),
    ).toHaveLength(1);
  });

  it("does not start a preview when a file selection resolves after navigation", async () => {
    const bridge = new FixtureBridge();
    const pending = deferred<SelectedFile | null>();
    bridge.hooks.set("choose_import_file", () => pending.promise);
    const { user } = await openImport(bridge);
    await user.click(screen.getByRole("button", { name: "Choose local file" }));
    await user.click(screen.getByRole("button", { name: "Help & about" }));
    await act(async () =>
      pending.resolve({ selectionId: "fictional-late", name: "fictional.csv" }),
    );
    expect(bridge.calls).not.toContain("preview_import");
    expect(
      screen.queryByRole("heading", { name: "Review your import" }),
    ).not.toBeInTheDocument();
  });

  it("cancels the exact token returned by a preview that resolves after navigation", async () => {
    const bridge = new FixtureBridge();
    const pending = deferred<ImportPreview>();
    const cancelled: unknown[] = [];
    bridge.hooks.set("preview_import", () => pending.promise);
    bridge.hooks.set("cancel_import", async (request) => {
      cancelled.push(request);
      return null;
    });
    const { user } = await openImport(bridge);
    await user.click(screen.getByRole("button", { name: "Choose local file" }));
    await user.click(screen.getByRole("button", { name: "Help & about" }));
    await act(async () =>
      pending.resolve({ ...bridge.preview, token: "fictional-late-preview" }),
    );
    await waitFor(() =>
      expect(cancelled).toEqual([{ token: "fictional-late-preview" }]),
    );
    expect(
      screen.queryByRole("heading", { name: "Review your import" }),
    ).not.toBeInTheDocument();
  });
});

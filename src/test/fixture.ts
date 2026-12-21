/** Fictional test-only adapter. Never imported by production entrypoints. */
import type {
  Bridge,
  CommandMap,
  Entry,
  EventMap,
  ImportPreview,
  Preferences,
  Snapshot,
} from "../types";
export const fictionalPassword = "Fictional-Only-Password!2026";
export function makeSnapshot(): Snapshot {
  return {
    name: "Fictional test vault",
    revision: 1,
    groups: [{ id: "g1", name: "Personal" }],
    entries: [
      {
        id: "e1",
        title: "Fictional Mail",
        username: "reader@example.invalid",
        url: "https://mail.example.invalid",
        notes: "Only fictional test notes",
        groupId: "g1",
        favorite: false,
        expiresAt: null,
        createdAt: 1000,
        updatedAt: 1000,
        passwordChangedAt: 1000,
      },
    ],
    settings: {
      autoLockMinutes: 5,
      clipboardSeconds: 20,
      revealSeconds: 5,
      lockOnBlur: false,
      theme: "light",
    },
  };
}
export function deferred<T>() {
  let resolve!: (value: T) => void, reject!: (reason: unknown) => void;
  const promise = new Promise<T>((yes, no) => {
    resolve = yes;
    reject = no;
  });
  return { promise, resolve, reject };
}
export class FixtureBridge implements Bridge {
  snapshot = makeSnapshot();
  exists = true;
  unlocked = false;
  calls: string[] = [];
  entryView: "table" | "grid" = "table";
  preferences: Preferences = {
    autoStart: false,
    silentStart: false,
    closeToTray: true,
    language: "en",
    quickSearchShortcut: "Ctrl+Alt+K",
  };
  lastEntryDraftKeys: string[] = [];
  passwords = new Map([["e1", "FictionalEntryOnly!2026"]]);
  handlers = new Map<string, (payload: unknown) => void>();
  hooks = new Map<string, (request: unknown) => Promise<unknown>>();
  preview: ImportPreview = {
    token: "preview-fictional",
    total: 1,
    valid: 1,
    duplicates: 0,
    groupCount: 1,
    validGroups: 1,
    newGroups: 1,
    headers: ["Title", "Username", "Password"],
    suggestedMapping: {
      title: 0,
      username: 1,
      password: 2,
      url: null,
      notes: null,
      group: null,
      expiresAt: null,
    },
    issues: [],
    samples: [
      {
        title: "Fictional imported",
        username: "import@example.invalid",
        duplicate: false,
      },
    ],
  };
  async listen<K extends keyof EventMap>(
    event: K,
    handler: (payload: EventMap[K]) => void,
  ) {
    this.handlers.set(event, handler as (payload: unknown) => void);
    return () => {
      this.handlers.delete(event);
    };
  }
  emit<K extends keyof EventMap>(event: K, payload: EventMap[K]) {
    if (event === "vault-locked") this.unlocked = false;
    this.handlers.get(event)?.(payload);
  }
  async invoke<K extends keyof CommandMap>(
    command: K,
    request: CommandMap[K]["request"],
  ): Promise<CommandMap[K]["response"]> {
    this.calls.push(command);
    const hook = this.hooks.get(command);
    if (hook) return (await hook(request)) as CommandMap[K]["response"];
    const req = request as unknown as Record<string, unknown> | undefined;
    const publicCommands = [
      "initialize_session",
      "get_status",
      "create_vault",
      "unlock_vault",
      "lock_vault",
      "choose_restore_file",
      "restore_vault",
      "cancel_import",
      "gesture_status",
      "get_preferences",
      "config_sync",
    ];
    if (!publicCommands.includes(command) && !this.unlocked)
      throw { code: "LOCKED", message: "The vault is locked." };
    let result: unknown = null;
    switch (command) {
      case "entry_view":
        if (req?.view === "table" || req?.view === "grid")
          this.entryView = req.view;
        result = this.entryView;
        break;
      case "config_sync":
        result = {
          registered: true,
          enabled: true,
          auto_sync: true,
          manager_auto_sync: false,
          last_synced_at: null,
          error_code: null,
          running: false,
        };
        break;
      case "verify_master_password":
        if (req?.masterPassword !== fictionalPassword)
          throw {
            code: "AUTH_FAILED",
            message: "The master password is incorrect.",
          };
        break;
      case "set_unlock_method":
        break;
      case "gesture_status":
        result = { enabled: false };
        break;
      case "get_preferences":
        result = this.preferences;
        break;
      case "update_preferences":
        this.preferences = {
          ...this.preferences,
          ...(req?.changes as Partial<Preferences>),
        };
        result = this.preferences;
        break;
      case "quick_shortcut_status":
        result = { registered: true };
        break;
      case "quick_window":
        break;
      case "initialize_session":
        this.emit("vault-locked", { reason: "window" });
        result = {
          exists: this.exists,
          unlocked: false,
          vaultPath: "/fictional/vault.qkv",
        };
        break;
      case "get_status":
        result = {
          exists: this.exists,
          unlocked: this.unlocked,
          vaultPath: "/fictional/vault.qkv",
        };
        break;
      case "create_vault":
        if (Array.from(String(req?.masterPassword)).length < 12)
          throw {
            code: "VALIDATION",
            message: "At least 12 characters required.",
          };
        this.exists = true;
        this.unlocked = true;
        this.snapshot = {
          ...makeSnapshot(),
          name: String(req?.name),
          entries: [],
          groups: [],
        };
        result = this.snapshot;
        break;
      case "unlock_vault":
        if (req?.masterPassword !== fictionalPassword)
          throw {
            code: "AUTHENTICATION",
            message: "The master password is incorrect.",
          };
        this.unlocked = true;
        result = this.snapshot;
        break;
      case "lock_vault":
        this.emit("vault-locked", { reason: "manual" });
        break;
      case "get_snapshot":
        result = this.snapshot;
        break;
      case "get_entry": {
        const entry = this.snapshot.entries.find((e) => e.id === req?.id);
        if (!entry) throw { code: "NOT_FOUND", message: "Entry not found." };
        result = {
          ...entry,
          password: this.passwords.get(entry.id) ?? "FictionalImportedOnly!",
        };
        break;
      }
      case "save_entry": {
        this.revision(req);
        const entry = (request as CommandMap["save_entry"]["request"]).entry;
        this.lastEntryDraftKeys = Object.keys(entry).sort();
        const id = entry.id || `fictional-${this.snapshot.revision}`;
        this.passwords.set(id, entry.password);
        const full = {
          ...entry,
          id,
          createdAt: 1000,
          updatedAt: Date.now(),
          passwordChangedAt: Date.now(),
        };
        const { password: omitted, ...summary } = full;
        void omitted;
        this.snapshot.entries = [
          ...this.snapshot.entries.filter((e) => e.id !== id),
          summary,
        ];
        this.snapshot.revision++;
        result = this.snapshot;
        break;
      }
      case "delete_entry":
        this.revision(req);
        this.snapshot.entries = this.snapshot.entries.filter(
          (e) => e.id !== req?.id,
        );
        this.passwords.delete(String(req?.id));
        this.snapshot.revision++;
        result = this.snapshot;
        break;
      case "delete_entries": {
        this.revision(req);
        const ids = (request as CommandMap["delete_entries"]["request"]).ids;
        if (
          !ids.length ||
          ids.some((id) => !this.snapshot.entries.some((e) => e.id === id))
        )
          throw { code: "NOT_FOUND", message: "Entry missing" };
        this.snapshot.entries = this.snapshot.entries.filter(
          (e) => !ids.includes(e.id),
        );
        this.snapshot.revision++;
        result = this.snapshot;
        break;
      }
      case "open_entry_url":
        break;
      case "export_collection":
        result = { path: "/fictional/export.qkx", createdAt: 1000 };
        break;
      case "save_group": {
        this.revision(req);
        const group = (request as CommandMap["save_group"]["request"]).group;
        const id = group.id || `group-${this.snapshot.revision}`;
        this.snapshot.groups = [
          ...this.snapshot.groups.filter((g) => g.id !== id),
          { ...group, id },
        ];
        this.snapshot.revision++;
        result = this.snapshot;
        break;
      }
      case "delete_group":
        this.revision(req);
        this.snapshot.groups = this.snapshot.groups.filter(
          (g) => g.id !== req?.id,
        );
        this.snapshot.entries = this.snapshot.entries.map((e) =>
          e.groupId === req?.id ? { ...e, groupId: null } : e,
        );
        this.snapshot.revision++;
        result = this.snapshot;
        break;
      case "update_settings":
        this.revision(req);
        this.snapshot.settings = (
          request as CommandMap["update_settings"]["request"]
        ).settings;
        this.snapshot.revision++;
        result = this.snapshot;
        break;
      case "generate_password":
        result = "FictionalGeneratedOnly!2026";
        break;
      case "copy_secret":
      case "copy_generated":
      case "record_activity":
      case "cancel_import":
        break;
      case "choose_import_file":
        result = {
          selectionId: "fictional-import",
          name: `fictional.${req?.format}`,
        };
        break;
      case "preview_import":
        result = this.preview;
        break;
      case "commit_import": {
        this.revision(req);
        if (!this.preview.valid && !this.preview.newGroups)
          throw { code: "VALIDATION", message: "Nothing to import." };
        const groupsAdded = this.preview.newGroups;
        for (let i = 0; i < groupsAdded; i++)
          this.snapshot.groups.push({
            id: `import-group-${i}`,
            name: `Fictional archive ${i}`,
          });
        for (let i = 0; i < this.preview.valid; i++)
          this.snapshot.entries.push({
            ...makeSnapshot().entries[0],
            id: `import-${i}`,
            title: "Fictional imported",
          });
        this.snapshot.revision++;
        result = {
          snapshot: this.snapshot,
          added: this.preview.valid,
          updated: 0,
          skipped: this.preview.total - this.preview.valid,
          groupsAdded,
        };
        break;
      }
      case "backup_vault":
        result = { path: "/fictional/backup.qkv", createdAt: 1000 };
        break;
      case "choose_restore_file":
        result = {
          selectionId: "fictional-backup",
          name: "fictional-backup.qkv",
        };
        break;
      case "restore_vault":
        if (req?.masterPassword !== fictionalPassword)
          throw {
            code: "AUTHENTICATION",
            message: "The backup password is incorrect.",
          };
        this.exists = true;
        this.unlocked = true;
        result = this.snapshot;
        break;
      case "security_report":
        result = { weak: ["e1"], reused: [], expired: [], old: ["e1"] };
        break;
      case "change_master_password": {
        if (req?.currentPassword !== fictionalPassword)
          throw {
            code: "AUTHENTICATION",
            message: "The master password is incorrect.",
          };
        const receipt = {
          changed: true as const,
          durabilityConfirmed: true,
          recoveryRekeyed: true,
          sessionLocked: false,
          warning: null,
        };
        this.emit("master-password-changed", receipt);
        result = receipt;
        break;
      }
      default:
        throw new Error("Unknown test command");
    }
    return structuredClone(result) as CommandMap[K]["response"];
  }
  private revision(req: Record<string, unknown> | undefined) {
    if (req?.revision !== this.snapshot.revision)
      throw {
        code: "CONFLICT",
        message: "The vault changed. Please reopen this form.",
      };
  }
  fullEntry(): Entry {
    return { ...this.snapshot.entries[0], password: this.passwords.get("e1")! };
  }
}

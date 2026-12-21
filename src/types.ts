/** QuietKey 0.2 recovered native IPC contract. No passwords in snapshots. */
export interface Settings {
  autoLockMinutes: number;
  clipboardSeconds: number;
  lockOnBlur: boolean;
  revealSeconds: number;
  theme: "light" | "dark" | "system";
}
export interface Preferences {
  autoStart: boolean;
  silentStart: boolean;
  closeToTray: boolean;
  language: "en" | "zh-CN";
  quickSearchShortcut: string;
  mainWindowShortcut?: string;
}
export interface QuickSearchResult {
  entries: {
    id: string;
    title: string;
    username: string;
    url: string;
    group: string;
  }[];
  total: number;
  theme: Settings["theme"];
}
export type UnlockMethod = "password" | "gesture" | "pin";
export interface Entry {
  id: string;
  title: string;
  username: string;
  password: string;
  url: string;
  notes: string;
  groupId: string | null;
  favorite: boolean;
  expiresAt: number | null;
  createdAt: number;
  updatedAt: number;
  passwordChangedAt: number;
}
export type EntrySummary = Omit<Entry, "password">;
export type EntryDraft = Omit<
  Entry,
  "createdAt" | "updatedAt" | "passwordChangedAt"
>;
export interface Group {
  id: string;
  name: string;
}
export interface Snapshot {
  name: string;
  revision: number;
  entries: EntrySummary[];
  groups: Group[];
  settings: Settings;
}
export interface Status {
  exists: boolean;
  unlocked: boolean;
  vaultPath: string;
}
export interface AppError {
  code: string;
  message: string;
}
export interface GeneratorOptions {
  length: number;
  uppercase: boolean;
  lowercase: boolean;
  digits: boolean;
  symbols: boolean;
  excludeAmbiguous: boolean;
}
export type ImportFormat = "csv" | "xml" | "kdbx" | "quietkey";
export interface SelectedFile {
  selectionId: string;
  name: string;
}
export interface CsvMapping {
  title: number | null;
  username: number | null;
  password: number | null;
  url: number | null;
  notes: number | null;
  group: number | null;
  expiresAt: number | null;
}
export interface ImportPreview {
  token: string;
  total: number;
  valid: number;
  duplicates: number;
  groupCount: number;
  validGroups: number;
  newGroups: number;
  headers: string[];
  suggestedMapping: CsvMapping | null;
  issues: { row: number; message: string }[];
  samples: { title: string; username: string; duplicate: boolean }[];
}
export type DuplicatePolicy = "skip" | "keepBoth" | "overwrite";
export interface ImportCommit {
  snapshot: Snapshot;
  added: number;
  updated: number;
  skipped: number;
  groupsAdded: number;
}
export interface BackupReceipt {
  path: string;
  createdAt: number;
}
export interface ChangePasswordReceipt {
  changed: true;
  durabilityConfirmed: boolean;
  recoveryRekeyed: boolean;
  sessionLocked: boolean;
  warning: string | null;
}
export interface SecurityReport {
  weak: string[];
  reused: string[];
  expired: string[];
  old: string[];
}
/** Every native command takes zero arguments or a single `request` object. */
export interface ConfigSyncStatus {
  connected?: boolean;
  registered: boolean;
  enabled: boolean;
  auto_sync: boolean;
  manager_auto_sync: boolean;
  last_synced_at: string | null;
  error_code: string | null;
  running: boolean;
  application_running?: boolean;
  pending?: boolean;
}
export interface CommandMap {
  config_sync: {
    request: {
      action: "status" | "run" | "enable" | "auto";
      enabled?: boolean;
    };
    response: ConfigSyncStatus;
  };
  quick_window: {
    request: { action: "hide" | "drag" | "show-main" | "devtools" };
    response: null;
  };
  quick_shortcut_status: {
    request: undefined;
    response: { registered: boolean; mainRegistered?: boolean };
  };
  quick_status: {
    request: undefined;
    response: { visible: boolean; authenticated: boolean; exists: boolean };
  };
  quick_authenticate: {
    request: {
      masterPassword: string | null;
      pattern: string | null;
      pin?: string | null;
    };
    response: null;
  };
  quick_search: { request: { query: string }; response: QuickSearchResult };
  quick_entry_notes: { request: { id: string }; response: string };
  quick_copy: {
    request: { entryId: string; field: "password" | "username" | "url" };
    response: null;
  };
  quick_activity: { request: undefined; response: null };
  quick_open_url: { request: { id: string }; response: null };
  get_preferences: { request: undefined; response: Preferences };
  entry_view: {
    request: { view?: "table" | "grid" };
    response: "table" | "grid";
  };
  update_preferences: {
    request: { changes: Partial<Preferences> };
    response: Preferences;
  };
  window_action: {
    request: {
      action:
        | "minimize"
        | "maximize"
        | "close"
        | "show"
        | "state"
        | "drag"
        | "devtools"
        | "quit";
    };
    response: boolean | null;
  };
  gesture_status: {
    request: undefined;
    response: {
      enabled: boolean;
      configured?: boolean;
      method?: UnlockMethod;
      pinConfigured?: boolean;
      pinEnabled?: boolean;
    };
  };
  verify_master_password: {
    request: { masterPassword: string };
    response: null;
  };
  set_unlock_method: {
    request: { method: UnlockMethod };
    response: null;
  };
  set_gesture: {
    request: { masterPassword: string; pattern: string };
    response: null;
  };
  remove_gesture: { request: undefined; response: null };
  unlock_gesture: { request: { pattern: string }; response: Snapshot };
  set_pin: { request: { masterPassword: string; pin: string }; response: null };
  remove_pin: { request: undefined; response: null };
  unlock_pin: { request: { pin: string }; response: Snapshot };
  initialize_session: { request: undefined; response: Status };
  get_status: { request: undefined; response: Status };
  create_vault: {
    request: { name: string; masterPassword: string };
    response: Snapshot;
  };
  unlock_vault: { request: { masterPassword: string }; response: Snapshot };
  lock_vault: { request: undefined; response: null };
  record_activity: { request: undefined; response: null };
  get_snapshot: { request: undefined; response: Snapshot };
  get_entry: { request: { id: string }; response: Entry };
  save_entry: {
    request: { entry: EntryDraft; revision: number };
    response: Snapshot;
  };
  delete_entry: {
    request: { id: string; revision: number };
    response: Snapshot;
  };
  delete_entries: {
    request: { ids: string[]; revision: number };
    response: Snapshot;
  };
  open_entry_url: { request: { id: string }; response: null };
  export_collection: {
    request: { masterPassword: string };
    response: BackupReceipt | null;
  };
  save_group: {
    request: { group: Group; revision: number };
    response: Snapshot;
  };
  delete_group: {
    request: { id: string; revision: number };
    response: Snapshot;
  };
  generate_password: { request: GeneratorOptions; response: string };
  copy_secret: {
    request: { entryId: string; field: "username" | "password" | "url" };
    response: null;
  };
  copy_generated: { request: { password: string }; response: null };
  choose_import_file: {
    request: { format: ImportFormat };
    response: SelectedFile | null;
  };
  preview_import: {
    request: {
      selectionId: string;
      format: ImportFormat;
      mapping: CsvMapping | null;
      sourcePassword: string | null;
    };
    response: ImportPreview;
  };
  commit_import: {
    request: { token: string; policy: DuplicatePolicy; revision: number };
    response: ImportCommit;
  };
  cancel_import: { request: { token: string | null }; response: null };
  backup_vault: { request: undefined; response: BackupReceipt | null };
  choose_restore_file: { request: undefined; response: SelectedFile | null };
  restore_vault: {
    request: { selectionId: string; masterPassword: string };
    response: Snapshot;
  };
  update_settings: {
    request: { settings: Settings; revision: number };
    response: Snapshot;
  };
  change_master_password: {
    request: { currentPassword: string; newPassword: string };
    response: ChangePasswordReceipt;
  };
  security_report: { request: undefined; response: SecurityReport };
}
export interface EventMap {
  "window-maximized": boolean;
  "quick-reset": null;
  "vault-updated": null;
  "preferences-updated": Preferences;
  "vault-locked": { reason: string };
  "vault-warning": string;
  "clipboard-warning": string;
  "master-password-changed": ChangePasswordReceipt;
}
export interface Bridge {
  invoke<K extends keyof CommandMap>(
    command: K,
    request: CommandMap[K]["request"],
  ): Promise<CommandMap[K]["response"]>;
  listen<K extends keyof EventMap>(
    event: K,
    handler: (payload: EventMap[K]) => void,
  ): Promise<() => void>;
}

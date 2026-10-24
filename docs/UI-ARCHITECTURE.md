# QuietKey frontend architecture, 0.2.0-recovered

This implementation was rebuilt in the recovered workspace. Earlier source and test results are not present and are not reused as evidence.

## Product boundary

React and TypeScript render the local Tauri application. `bridge.ts` uses official `@tauri-apps/api` functions. Typed logical commands are wrapped in the native `invoke_backend` dispatcher; `types.ts` and `API.md` define the complete contract. Rust is authoritative for encryption, authentication, file access, revision/generation checks, native activity timing, clipboard ownership, imports and backups. JavaScript does not encrypt or persist a real vault.

An ordinary production browser displays Desktop required. It has no demo fallback, account login, localStorage, sessionStorage, IndexedDB, analytics, external assets or cloud calls. Test-only adapters live under `src/test`; a separately named `e2e/fixture.html` explicitly labels itself FICTIONAL TEST HARNESS / MEMORY ONLY / NO REAL CREDENTIALS. Neither is reachable from the production entry bundle.

## Session safety

`VaultSession` is an external store consumed by React `useSyncExternalStore`. Event handlers subscribe before `initialize_session`. That native handshake always locks an earlier WebView session; its own lock event is allowed to invalidate memory without discarding the locked Status result. The UI remains initializing until the result arrives. Later status reads never recreate a Snapshot or reset idle time.

All read/mutation promises capture an epoch. A lock immediately drops the Snapshot, increments the epoch, and unmounts the workspace. Old success or failure responses are ignored. Current LOCKED and live-persistence errors fail closed; CANCELLED and BACKUP_UNCERTAIN do not imply a native lock. Native lock events trigger only a safe status refresh, covering first-create/recovery commit races without exposing data. COMPLETED_SESSION_CHANGED uses a fixed warning against blind retries. Global native warning/rekey receipts survive ordinary late-request suppression.

A successful restore or rekey advances the epoch even if its revision matches the prior vault. Workspace keys clear old detail/editor/import/generated/revealed state. JavaScript references are released, but garbage-collected runtimes do not guarantee physical memory zeroization; documentation does not claim otherwise. Master password strings are never trimmed or normalized. UI length validation counts Unicode codepoints.

The frontend reports activity only for trusted pointer/keyboard input, throttled to at most once every five seconds. Polling and synthetic events are not activity. Native lock-on-blur remains authoritative.

## Views and interactions

Welcome; create; unlock; vault collection; search/filter/sort; favorites; detail with timed reveal; editor; generator; groups; CSV/XML/KDBX import; backups/restore; settings; security; help. Search and filtering are stable and pagination resets with criteria. At most 100 entry/security rows and 60 group cards mount at a time. Passwords are never part of collection summaries.

Effect-driven detail and security reads use an independent active flag per effect, never a submission-deduplication hook. React StrictMode cleanup/setup and concurrent revision updates therefore do not strand a view in a permanent loading state. `useTask` is reserved for user submissions and guards repeated clicks.

Form controls have explicit labels and separate descriptions. Dialogs trap Tab, restore focus and refuse Escape while a submission is running. Global collection shortcuts ignore dialogs. Narrow navigation makes hidden sidebar/main sections inert, traps focus while open, restores focus and responds to viewport changes. Password strings wrap instead of overflowing. Expiry inputs map a local calendar date to local end-of-day epoch milliseconds.

## Import integrity

Only native-selected opaque IDs and cached preview tokens cross the UI. Passwords are absent from preview samples. CSV aliases only suggest mapping; explicit Apply column mapping is required. Group counts show raw source paths, application-valid paths and genuinely new groups. A group-only import is enabled only if newGroups > 0 and the user explicitly confirms empty-group creation. Results use actual groupsAdded and never claim entries were added when none were. Invalid/empty/existing-only no-op files cannot submit. A preview arriving after navigation is discarded and only its own token is cancelled; an older token must not clear a newer native preview.

## Tooling

Node 24.19.0 was used in this recovery. Exact dependencies are locked in package-lock.json. `npm ci`, `npm run check`, `npm run format:check` and `npm run test:e2e` are the supported workflows. The browser runner defaults to Playwright's matched installed Chromium. `CHROMIUM_PATH` may select a known local Chromium; Chromium sandbox remains enabled. No untrusted extensions or browser security overrides are configured.

See UI-QA.md for actual new run results and environment limitations. DOM tests are not a substitute for native WebView, OS clipboard/dialog or visual verification.

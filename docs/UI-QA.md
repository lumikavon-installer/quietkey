# Frontend verification: recovered version

All results below belong to this new 0.2.0-recovered implementation. No historical pass count or source hash is inherited.

## Environment and commands

- Node 24.19.0, npm 11.9.0; official registry packages pinned by package-lock.json.
- Writable npm cache: `/tmp/quietkey-recovered-npm-cache`.
- `npm run check`: Vitest / JSDOM, then strict TypeScript and Vite production build.
- `npm run format:check`: repository frontend formatting.
- `npm run test:e2e`: Playwright browser tests, preserving Chromium sandbox. Default browser is Playwright's matching installation; CHROMIUM_PATH is an optional explicit local browser path.
- All passwords, addresses, filenames and vault contents in tests are fictional. Real credentials were never read.

## New evidence

1. `evidence/ui-first-build.log`: first recovered production build and strict TypeScript pass.
2. `evidence/ui-session-first-tests.log`: first 19 session tests passed.
3. `evidence/ui-first-full-tests.log`: first 45-case run had nine failures. These exposed explicit input labels being polluted by adjacent hints/buttons, concatenated accessible entry/stat names, and a test fixture that did not hold both StrictMode initial detail requests. Input labels and descriptions were separated, row/stat/search accessible names were made explicit. All original cases were retained.
4. `evidence/ui-accessible-labels-tests.log`: 44/45 after accessibility fixes; only the StrictMode fixture assumption remained. The fixture now holds both initial reads, then releases a new revision read independently; production effect semantics were not weakened.
5. `evidence/ui-new-full-check.log`: 56/56 fresh tests passed, then strict TypeScript and production build passed. Coverage includes every normal UI route, native dispatcher wrapping, initial hard lock, stale reads/errors, committed outcome notices, restore/rekey epoch transitions, strict-mode details/security, concurrent revision detail reload, CRUD, group retention, group-only import, no-op prevention, explicit CSV mapping, late-lock rejection, 50,000-entry bounded rendering, mobile inert/focus behavior, local expiry and Unicode validation.
6. `evidence/npm-audit-all.json` and `evidence/npm-audit-production.json`: both report zero advisories at the time of this recovery run. This is a dependency scan, not a security certification.
7. `evidence/ui-playwright-attempt.log`: all four browser tests were blocked at Chromium launch. The installed `/usr/bin/chromium` aborted with `process_singleton_posix.cc ... socket() failed: Operation not permitted`, plus a crashpad-directory error. No page was rendered and no screenshot was produced. Sandbox was kept enabled. This is an unverified browser/visual stage, not a passed E2E result or a demonstrated product failure.

Additional new checks are recorded below as they complete. Test failures and blocked attempts are retained rather than overwritten.

## Verification limits

JSDOM verifies DOM state and JavaScript focus/inert attributes, not visual layout or actual WebView focus. The test-only Bridge is independent fictional memory state, not cryptographic validation. Real Rust service, encrypted file round trips, OS clipboard ownership, file dialogs, blur/suspend locking and native Tauri transport must be verified separately. Browser fixture HTML is a diagnostic entry only and is not included in the production Vite build. Do not enter real credentials into it.

## Manual native acceptance checklist

Use a disposable fictional vault. Create, lock, unlock, reload, add/edit/favorite/delete, search/filter/sort, create/delete groups with entry retention, generate/copy, timed reveal, CSV column remapping and duplicate policies, XML named empty groups, KDBX password errors, backup, restore while locked/missing, rekey with external-backup explanation, idle/blur lock, clipboard ownership warning and dark/system themes. Verify Tab/Shift-Tab/Escape focus behavior in every dialog and at narrow widths. Test interrupted native dialogs, navigation during pending preview, lock during writes and cancellation; confirm no late response repopulates private views. Verify that opening index.html in an ordinary production browser provides no vault backend.

## Final frontend checkpoint

`evidence/ui-freeze-check.log` records 64/64 tests, strict TypeScript, build and formatting passing after additional cases for failed native-event initialization, create-then-lock existence refresh, handshake loading, late preview cleanup, dialog shortcut isolation, and pinned entry/group/settings edit revisions. Pinning the form's base revision prevents a newer Snapshot from silently authorizing stale draft writes. `evidence/ui-final-check.log` preserves an earlier 60-case pass whose formatting stage caught a non-idempotent initial Prettier layout; the source was formatted and the full check repeated, not omitted.

The final checkpoint also adjusts narrow-screen action labels and dark hover colors, and makes current-generation cancellation visible without falsely locking the native session. The final repeat covering these exact bytes is `evidence/ui-final-verified.log`. Browser launch remains blocked as described above; no visual pass is claimed.

The final IPC projection check adds a 65th regression: favorite/edit submissions contain exactly EntryDraft fields, excluding read-only timestamps. `evidence/ui-contract-freeze-check.log` is the full repeat after this final source change. Earlier pass logs remain as historical recovery steps.

## Real Rust service integration runner

`npm run test:native-ui` is opt-in and fails explicitly if its new native test binary is not configured. It does not substitute a mock or silently skip. The test-only JSON stdio adapter calls the same Rust AppService::dispatch used by the production Tauri dispatcher, with native file choosers replaced by fixed fictional fixtures and clipboard operations replaced by the driver's isolated test backend. It does not test the actual Tauri/WebView transport or OS UI.

Compile the new headless native test target using the parent project's documented Cargo setup, then set `QUIETKEY_NATIVE_TEST_BINARY` to the returned executable and run `npm run test:native-ui`. The adapter launches `--ignored --exact stdio_tests::real_rust_stdio_driver --nocapture`. Readiness uses protocol 1; native events are delivered before each response. Each request has a bounded 60-second timeout, each journey 120 seconds. Raw protocol payloads and process stderr are never logged or persisted by the adapter. Normal output records test results only.

The two journeys use production-default KDFs and real encrypted file writes: named empty XML groups plus encrypted backup/fresh-service decryption; CSV mapping/import plus UI create/edit/delete, fresh-service decryption, reload hard-lock and explicit password reveal after re-unlock. EOF must exit successfully and delete the driver's known owned temporary root. No historical driver binary or result is accepted. Results will be added only after an actual new run.

### New real-service result

`evidence/ui-real-rust-first.log` passed both real-service journeys and all 65 ordinary cases (67 total) because the first config merged include arrays. This was a runner-scope issue, not a product failure; `vitest.native.config.ts` now defines its own explicit one-file include. `evidence/ui-real-rust-isolated.log` is the repeat with only the two real-service cases. Both passed with unchanged assertions, real default KDFs, independent live/backup decryption and successful EOF-owned-directory cleanup. No timeout or retry budget was widened.

The newly compiled binary and SHA256 are recorded in `evidence/ui-real-rust-binary.txt`. The production frontend source remains byte-identical to `evidence/ui-production-files.sha256` from the 65-test checkpoint. Native integration adds only test code, configuration, package scripts and this documentation. A one-off exec transport disconnect occurred while polling; the running test session completed and its terminal output was recovered. It was not treated as a missing or successful result without verification.

To reproduce the native service runner on this workspace:

```sh
source scripts/env.sh
cargo test -p quietkey-desktop --lib --no-default-features --no-run
# Copy the newly printed test executable path, not a historical binary.
QUIETKEY_NATIVE_TEST_BINARY="/absolute/path/from/cargo/output" npm run test:native-ui
```

The headless test target does not need GTK or WebView libraries. The production desktop build does; this headless pass does not imply desktop compilation or GUI acceptance.

## Route-driven page review on Windows

The state-based navigation in `src/App.tsx` and its nested views was reviewed by 14 independent page agents. Favorites is counted separately from All entries, giving 14 user-facing views. The current page inventory, original findings, resolutions and evidence are in [PAGE-REVIEW.md](PAGE-REVIEW.md).

The final verification for this change passed **155 Vitest/JSDOM tests**, strict TypeScript, the Vite production build and **14 Chrome/Playwright tests**. These replace the earlier UI checkpoint counts for the changed frontend; earlier evidence remains historical. Browser coverage now includes every workspace page at desktop and 390px widths, creation, details, editing, grouped/favorite defaults, import review, restore isolation, Help shortcuts, and both directions of modal breakpoint changes. Modal content is portaled outside the React app root so responsive navigation cannot overwrite its background isolation.

Final run logs are `evidence/page-review/final-verified-check.log` and `evidence/page-review/e2e-clean.log`. Initial failed runs and the independent integration review remain in that directory. These results use fictional in-memory data and do not imply native Tauri/WebView, system clipboard, real file dialogs or encrypted-storage acceptance.

For a free local port and an installed system Chrome, PowerShell reproduction is:

```powershell
npm ci
npm run check
npm run format:check
$env:QUIETKEY_E2E_PORT = "1437"
$env:CHROMIUM_PATH = "C:/Program Files/Google/Chrome/Application/chrome.exe"
npm run test:e2e -- --workers=2
```

`QUIETKEY_E2E_PORT` defaults to 1420. The installed Node was 24.12.0; npm emitted engine warnings against the declared 24.19+ requirement, although the recorded checks completed. Use the declared Node version for a supported reproduction environment.

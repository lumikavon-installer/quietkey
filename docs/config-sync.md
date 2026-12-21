# Desktop preference synchronization

quiet-key registers `quietkey:preferences` through the sibling
`2-ai-config-manager/integrations/rust` crate. Build with the two updated
checkouts side by side. The header shows connection, progress, pending changes,
success or failure. Settings → Sync shows registration and the last successful
run, and provides Sync now and participation controls. The manager owns the
repository and the automatic schedule.

Only `language`, `silentStart`, `closeToTray` and `quickSearchShortcut` are
exported. Login launch, the main-window shortcut, window placement, entry view
and the vault are local settings. The callback compares the current digest
under the same lock that guards atomic preference saves. Settings submit only
fields edited by the user. A saved update refreshes the desktop and open forms.
Version metadata lives in the local app data `config-sync` directory.

The manager selects the newer timestamped snapshot. On first use, existing
portable edits use the preference file's modification time, capped at the
current time. Untouched defaults start at the Unix epoch. If both sides have
that baseline timestamp, the existing remote snapshot wins. Imported versions
retain the remote timestamp. The journal records the post-normalization digest,
so a concurrent local save cannot inherit an unrelated remote timestamp.
Registration retries while the manager is absent and after it restarts. Both
products use filesystem-path AF_UNIX on supported Windows and Linux hosts.

Focused tests use temporary preferences and a synthetic vault sentinel:

```text
cargo +1.90.0 test --locked -p quietkey-desktop config_sync --lib
cargo +1.90.0 check --locked -p quietkey-desktop --features desktop --all-targets
npm test -- src/test/desktop-features.test.tsx
npm run build
```

Native shortcut registration, privacy/vault behavior and installers require
separate native acceptance; unit tests never open the user's vault or manager.

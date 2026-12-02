# Desktop preference synchronization

quiet-key registers `quietkey:preferences` at startup using the sibling
`2-ai-config-manager/integrations/rust` crate. Keep that repository next to this
one when building, including in CI. The Settings page provides Sync now,
enabled/automatic controls, registration, manager schedule status, last sync,
and fixed error codes. Automatic participation belongs to this application;
the manager still controls the schedule.

Only `language`, `silentStart`, `closeToTray` and `quickSearchShortcut` are
exported. `autoStart`, vault data/settings, unlock credentials and permission
grants remain local. Both the callback and ordinary preference saves use
`ShortcutSettings::updating`, including digest comparison, shortcut registration
and atomic preference persistence. Callbacks emit `preferences-updated`.
An open dirty form retains its draft; saving merges its changed fields into the
latest preferences. Metadata lives under the local app data `config-sync`
directory. The bridge is released at process exit.

The manager selects the newer timestamped snapshot and checks the local digest
before applying it. The bridge retries registration while the manager is absent;
the manager's own automation settings and configured repository determine when
sync runs. This application currently stores preferences as JSON and does not
have a `config.yaml` file; no arbitrary YAML file is registered or synchronized.

Focused tests use temporary preferences and a synthetic vault sentinel:

```text
cargo +1.90.0 test --locked -p quietkey-desktop config_sync --lib
cargo +1.90.0 check --locked -p quietkey-desktop --features desktop --all-targets
npm test -- src/test/desktop-features.test.tsx
npm run build
```

Native shortcut registration, privacy/vault behavior and installers require
separate native acceptance; unit tests never open the user's vault or manager.

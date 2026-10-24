# Desktop additions

## Window and tray

The native window is frameless. The top bar supports dragging and double-click maximize/restore; minimize, maximize/restore and close buttons are at the right. Development (`npm run tauri -- dev`) shows a DevTools toggle. The production window command rejects DevTools.

The tray menu offers Show, Lock and Quit; double-click restores the window. Close-to-tray locks the vault before hiding. Disable it to exit on close. Silent startup hides the initial window and keeps the tray available. Autostart registers the current executable for the current user (Windows Run registry, Linux autostart desktop file). Moving the executable requires toggling autostart off and on to update its path.

Desktop preferences are stored separately from the encrypted vault so startup and language work before authentication. Settings has General, Privacy & appearance, Unlock methods and Master password tabs. English/Chinese selection applies to navigation, authentication, settings, entries and favorites, groups, import and preview, backups and restore, security checks, help/about and password generation, including empty states and dialogs. Product names, file formats, user content and shortcuts retain their original spelling.

## Gesture and PIN

Choose Password unlock, Gesture unlock or PIN unlock under Settings → Unlock methods. Password mode preserves stored credentials while disabling their use for authentication. Setting or changing a pattern opens a dialog: verify the current master password, then draw 4–9 distinct points and repeat. PIN setup verifies the master password and requires matching 4–12 digit PIN entries. Cancel discards the draft. Changing the master password also uses a dialog; closing it clears all password fields. Dragging across an unused midpoint automatically includes it. Keyboard users select points with Tab/Enter, then Confirm pattern.

PIN credentials use the same encrypted envelope and Windows DPAPI binding as gestures, stored separately as pin.qkp. A failed PIN creates a persistent pin.blocked marker and requires the master password, including after restart. PIN works for both main-window unlocking and independent quick-search authentication. Changing the master password or restoring the vault removes PIN credentials. PIN files are excluded from backups and source control. PINs have less entropy than master passwords; the same Linux/offline-guessing limitations described for patterns below apply.

The optional local credential encrypts the master password with the existing Argon2id/XChaCha20-Poly1305 envelope. Windows additionally binds the encrypted credential to the Windows user using DPAPI. It is stored separately as gesture.qkg, never included in encrypted backups. A failed gesture sets a persistent block; successful master-password unlock removes the block. Password changes and restore remove the gesture. The main vault encryption format is unchanged.

Patterns have much less entropy than a strong master password. On Linux the encrypted credential has no DPAPI wrapper and can be guessed offline by a local attacker who obtains the file; use a master password alone if this tradeoff is unacceptable. The persistent attempt block controls application attempts, not offline attacks or a malicious process with the same account access.

## Search and clipboard

Ctrl+Alt+K toggles a separate compact search window, including while QuietKey is in the tray or another app has focus. Every opening requires fresh password or configured gesture authentication. Gesture failure requires the master password. This read-only session does not unlock the main window; its renderer cannot call main-vault read, edit, delete or export commands. Hiding, closing, locking, inactivity, source-vault changes or a changed session generation invalidate it. A copy keeps its bounded clipboard lease when the search window hides, allowing the user to paste into another application.

After authentication, the window contains one search input and a results panel. It matches literal, case-insensitive substrings in titles, usernames, URLs, notes and group labels, including Unicode and punctuation. It displays up to the first 100 matches with the total count; passwords are never part of the search response. Use Up/Down to select, Enter to copy the password, Shift+Enter to copy the username, Alt+Enter to copy the URL, Ctrl+Enter to open the URL, or the buttons beneath the results. Modified shortcuts work throughout the window; plain Enter keeps focused buttons' native behavior. The backend validates URLs as HTTP/HTTPS without embedded credentials before opening the system browser. Escape or the close button hides the window and clears the query/results. Password copies retain the fixed 30-second cleanup.

Settings → General → Quick search shortcut accepts a recorded key combination or a typed accelerator, default Ctrl+Alt+K. Saving registers the replacement before releasing the previous shortcut; a registration conflict leaves the existing shortcut and saved preferences intact and reports an error. The setting is stored in desktop preferences and old files acquire the default automatically. The tray also offers Quick search, and General settings has an Open quick search button.

Ctrl+P opens a quick-search panel from every unlocked workspace page. Search matches title, username, URL, notes and group. Up/Down selects, Enter opens details, Escape dismisses; a result can copy its password without displaying it. Locking unmounts the panel.

The quick-search panel is centered horizontally near the upper part of the application window. The unlocked sidebar starts with the vault identity and navigation; the duplicate QuietKey logo and title have been removed.

Entry table actions keep View, Edit and Copy password directly available. The More dropdown offers Copy username, Copy website, Open website and Delete; deletion requires confirmation. The dropdown supports keyboard opening, Escape and outside-click dismissal. Table and grid views support entry checkboxes, selecting the current page, clearing selection and deleting the selected entries in one revision-checked transaction after confirmation. The password generator and entry editor default to 12 characters.

Successful password copies from the table, entry details and quick search show a lower-right notification for four seconds; another successful copy restarts that notification's deadline. Copy failures show an error without a new success notification. This notification does not change the native clipboard lease described below. Entry details also offers Open website; the backend accepts only HTTP/HTTPS URLs without embedded credentials and delegates them to the system's default browser.

View opens an independent right-hand drawer without resizing the table. Escape, the close button or clicking the backdrop dismisses it and restores focus to the opener. Details opened from quick search and security review use the same drawer. Editing temporarily replaces the drawer, then returns to refreshed details; locking clears the drawer and its loaded secret.

Passwords and generated passwords use a fixed 30-second clipboard lease, regardless of the configurable username/URL timeout. The native timer works while hidden in the tray. Cleanup preserves clipboard content subsequently copied by the user; a newer QuietKey copy resets the timer. Lock and exit clear earlier. System history and external clipboard managers cannot be retroactively recalled.

## Encrypted collection transfer

The import page supports encrypted proprietary `.qkx` import and export alongside KeePass 2 KDBX, XML and CSV import. Exports use an independent password of at least 12 characters and a native save dialog. Import previews and merges entries and groups, including empty groups; the native format preserves favorites, timestamps and exact group labels. Current vault settings are retained. See [import compatibility](IMPORT_COMPATIBILITY.md) for supported KDBX versions, limits and duplicate handling.

## Local automation

Windows 10/11 and Linux use AF_UNIX, with a per-process bearer token stored in the local data directory's socket.json. No TCP listener is created. Linux socket permissions are 0600 within the existing 0700 data directory; Windows relies on the user profile's local data directory access control. The protocol is one bounded JSON request per connection (1 MiB maximum, 8 concurrent connections, read/write deadlines). Treat same-account local processes as trusted: a process able to read socket.json can perform the same operations as the UI, including reading unlocked secrets.

The skill at skills/quietkey includes a Python client, complete command reference and sample evaluation prompts. CPython Windows without socket.AF_UNIX uses Winsock AF_UNIX through ctypes. Native writes emit events so the React session refreshes; lock events immediately clear the UI. File operations retain native selection dialogs and selection tokens.

For isolated native development verification only, debug builds support QUIETKEY_DEV_DATA_DIR. Release ignores it. scripts/native-smoke.py targets evidence/native-smoke/socket.json and only uses fictional data. Native results are recorded in evidence/native-smoke-results.json.

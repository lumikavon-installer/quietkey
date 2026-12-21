# quiet-key-cli

`quiet-key-cli` connects to the running quiet-key (密钥管家) application using its local socket and existing session. Build it with `cargo build -p quietkey-desktop --bin quiet-key-cli`.

```sh
quiet-key-cli --help
quiet-key-cli get_status
quiet-key-cli --data-dir /path/to/app-data get_status
quiet-key-cli --endpoint /path/to/socket.json get_status
quiet-key-cli get_entry '{"id":"entry-id"}'
secret-provider | quiet-key-cli --stdin unlock_vault
```

Use `--stdin` or `--request -` to pass secrets from a secure input source. Keep secrets out of shell commands. Pass a single JSON value. Use `--request JSON` for non-sensitive requests. If you omit the request, the CLI sends `null`.

The default endpoint is `%LOCALAPPDATA%/app.quietkey.recovered/socket.json` on Windows and `${XDG_DATA_HOME:-$HOME/.local/share}/app.quietkey.recovered/socket.json` on Linux.

| Exit status | Meaning                                                                                 | Output                          |
| ----------- | --------------------------------------------------------------------------------------- | ------------------------------- |
| `0`         | The application accepted the command, or you requested help.                            | JSON response or help on stdout |
| `1`         | The application returned `ok: false`.                                                   | JSON response on stdout         |
| `2`         | The CLI could not parse the arguments, reach the application, or read a valid response. | JSON error on stderr            |

See the command reference for request formats. [Command reference](../skills/quietkey/references/commands.md)

## Packages

- **Windows** installs `quiet-key-cli.exe` in the native `%WINDIR%\System32` and requires administrator privileges. The installer language sets the Start menu and optional desktop shortcut names. `install-language.txt`, next to `quiet-key.exe`, supplies the application's initial language.
- **Linux** DEB and RPM packages install `quiet-key-cli` in `/usr/local/bin`. To choose the launcher name and initial app language at install time, set `QUIETKEY_INSTALL_LANGUAGE` to `en` or `zh-CN`. Without an explicit choice, the launcher follows the desktop locale. Upgrades retain a previous choice.

```sh
sudo env QUIETKEY_INSTALL_LANGUAGE=zh-CN apt install ./quiet-key_0.2.2_amd64.deb
sudo env QUIETKEY_INSTALL_LANGUAGE=en dnf install ./quiet-key-0.2.2-1.x86_64.rpm
```

Build packages for the platform you are on.

```sh
# Windows
npm run tauri -- build --bundles nsis --config src-tauri/tauri.package.windows.json

# Linux
npm run tauri -- build --bundles deb,rpm --config src-tauri/tauri.package.linux.json
```

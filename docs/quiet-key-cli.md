# quiet-key-cli

`quiet-key-cli` connects to a running QuietKey desktop application using its local socket and existing session. Build it with `cargo build -p quietkey-desktop --bin quiet-key-cli`.

```sh
quiet-key-cli --help
quiet-key-cli get_status
quiet-key-cli --data-dir /path/to/app-data get_status
quiet-key-cli --endpoint /path/to/socket.json get_status
quiet-key-cli get_entry '{"id":"entry-id"}'
secret-provider | quiet-key-cli --stdin unlock_vault
```

Use `--stdin` or `--request -` for secrets and supply the JSON through a secure input source; do not put the secret in a shell command. Input must be a single JSON value. `--request JSON` is also available for non-sensitive requests; omitting the request sends `null`. By default the endpoint is `%LOCALAPPDATA%/app.quietkey.recovered/socket.json` on Windows or `${XDG_DATA_HOME:-$HOME/.local/share}/app.quietkey.recovered/socket.json` on Linux.

The server response is printed as JSON to standard output. A response with `ok: false` exits with status 1. Client errors are printed as JSON to standard error and also exit with status 1. See `skills/quietkey/references/commands.md` for available commands and their request formats.

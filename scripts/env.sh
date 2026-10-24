#!/usr/bin/env bash
# Optional convenience for this recovery workspace. Standard user-installed Rust
# always takes precedence; downloaded private toolchains are never required.
if ! command -v cargo >/dev/null 2>&1; then
  _quietkey_root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
  if [[ -x "${CARGO_HOME:-$HOME/.cargo}/bin/cargo" ]]; then
    export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
  elif [[ -x "$_quietkey_root/.quietkey-recovery-tools/cargo/bin/cargo" ]]; then
    export CARGO_HOME="${CARGO_HOME:-$_quietkey_root/.quietkey-recovery-tools/cargo}"
    export RUSTUP_HOME="${RUSTUP_HOME:-$_quietkey_root/.quietkey-recovery-tools/rustup}"
    export PATH="$CARGO_HOME/bin:$PATH"
  else
    printf 'Rust is not available. Install the official stable Rust toolchain: https://rustup.rs\n' >&2
    unset _quietkey_root
    return 1 2>/dev/null || exit 1
  fi
  unset _quietkey_root
fi

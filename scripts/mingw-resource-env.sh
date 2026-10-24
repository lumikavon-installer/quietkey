#!/usr/bin/env bash
# Source from a fresh Linux amd64 Bash shell for Windows resource compilation.
# Only PATH is changed beyond the existing Rust convenience environment.
if [[ "$(uname -s)" != Linux || "$(uname -m)" != x86_64 ]]; then
  printf 'This optional Debian MinGW resource SDK requires Linux amd64.\n' >&2
  return 1 2>/dev/null || exit 1
fi
_quietkey_scripts="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
source "$_quietkey_scripts/env.sh"
export QUIETKEY_MINGW_ROOT="${QUIETKEY_MINGW_ROOT:-$(cd -- "$_quietkey_scripts/../.." && pwd)/.quietkey-recovery-tools/mingw}"
unset _quietkey_scripts
if [[ ! -x "$QUIETKEY_MINGW_ROOT/usr/bin/x86_64-w64-mingw32-windres" || ! -x "$QUIETKEY_MINGW_ROOT/usr/bin/x86_64-w64-mingw32-gcc" || ! -f "$QUIETKEY_MINGW_ROOT/usr/x86_64-w64-mingw32/include/winres.h" ]]; then
  printf 'Missing genuine MinGW resource tools/headers: %s\n' "$QUIETKEY_MINGW_ROOT" >&2
  return 1 2>/dev/null || exit 1
fi
export PATH="$QUIETKEY_MINGW_ROOT/usr/bin:$PATH"
# This does not claim a complete Windows executable linker/runtime setup.

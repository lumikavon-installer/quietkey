#!/usr/bin/env bash
# Source from Bash. Optional, matching-host Debian 13 amd64 development overlay.
# No installation, system configuration, RPATH or sandbox override is performed.
if [[ "$(uname -s)" != Linux || "$(uname -m)" != x86_64 ]]; then
  printf 'This optional sysroot supports Debian 13 amd64 only.\n' >&2
  return 1 2>/dev/null || exit 1
fi
_quietkey_scripts="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
source "$_quietkey_scripts/env.sh"
export QUIETKEY_LINUX_SYSROOT="${QUIETKEY_LINUX_SYSROOT:-$(cd -- "$_quietkey_scripts/../.." && pwd)/.quietkey-recovery-tools/sysroot}"
unset _quietkey_scripts
if [[ ! -f "$QUIETKEY_LINUX_SYSROOT/usr/lib/x86_64-linux-gnu/pkgconfig/gtk+-3.0.pc" || ! -f "$QUIETKEY_LINUX_SYSROOT/usr/lib/x86_64-linux-gnu/pkgconfig/webkit2gtk-4.1.pc" ]]; then
  printf 'Missing prepared GTK/WebKit development sysroot: %s\n' "$QUIETKEY_LINUX_SYSROOT" >&2
  return 1 2>/dev/null || exit 1
fi
export PKG_CONFIG_SYSROOT_DIR="$QUIETKEY_LINUX_SYSROOT"
export PKG_CONFIG_LIBDIR="$QUIETKEY_LINUX_SYSROOT/usr/lib/x86_64-linux-gnu/pkgconfig:$QUIETKEY_LINUX_SYSROOT/usr/share/pkgconfig"
export PKG_CONFIG_PATH="$PKG_CONFIG_LIBDIR"
export LIBRARY_PATH="$QUIETKEY_LINUX_SYSROOT/usr/lib/x86_64-linux-gnu:$QUIETKEY_LINUX_SYSROOT/lib/x86_64-linux-gnu"
export LD_LIBRARY_PATH="$LIBRARY_PATH"
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-2}"
export CARGO_INCREMENTAL="${CARGO_INCREMENTAL:-0}"
# The host compiler, ELF loader and libc linker scripts remain host-dependent.
# Do not distribute this environment as an application runtime.

if ! pkg-config --exists gtk+-3.0 webkit2gtk-4.1; then
  printf 'Incomplete sysroot dependencies; inspect pkg-config errors before building.\n' >&2
  return 1 2>/dev/null || exit 1
fi

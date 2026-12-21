#!/bin/sh
set -eu

case "${1-}" in
    purge|0)
        rm -f /etc/quiet-key/language
        rmdir /etc/quiet-key 2>/dev/null || true
        ;;
esac

#!/bin/sh
set -eu

case "${1-}" in
    configure|[0-9]*) ;;
    *) exit 0 ;;
esac

language_file=/etc/quiet-key/language
desktop_file=/usr/share/applications/quiet-key.desktop
language=${QUIETKEY_INSTALL_LANGUAGE:-}
if [ -z "$language" ] && [ -f "$language_file" ]; then
    language=$(cat "$language_file")
fi

case "$language" in
    '') exit 0 ;;
    en) name=quiet-key ;;
    zh-CN) name=密钥管家 ;;
    *) printf '%s\n' 'QUIETKEY_INSTALL_LANGUAGE must be en or zh-CN.' >&2; exit 1 ;;
esac

install -d -m 0755 /etc/quiet-key
language_stage=$(mktemp /etc/quiet-key/.language.XXXXXX)
desktop_stage=''
trap 'rm -f "$language_stage"; if [ -n "$desktop_stage" ]; then rm -f "$desktop_stage"; fi' EXIT
desktop_stage=$(mktemp /usr/share/applications/.quiet-key.XXXXXX)
printf '%s\n' "$language" > "$language_stage"
sed -e "s/^Name=.*/Name=$name/" -e '/^Name\[/d' "$desktop_file" > "$desktop_stage"
chmod 0644 "$language_stage" "$desktop_stage"
mv -f "$desktop_stage" "$desktop_file"
mv -f "$language_stage" "$language_file"

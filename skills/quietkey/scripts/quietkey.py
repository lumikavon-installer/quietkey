#!/usr/bin/env python3
"""QuietKey local AF_UNIX client. Requests come from stdin, never shell arguments."""
import argparse
import json
import os
from pathlib import Path
import socket
import sys

def windows_exchange(path, payload):
    """CPython Windows omits AF_UNIX; use the same Winsock AF_UNIX transport."""
    import ctypes as c
    from ctypes import wintypes as w
    ws = c.WinDLL("Ws2_32.dll")
    ws.socket.argtypes = [c.c_int, c.c_int, c.c_int]
    ws.socket.restype = c.c_size_t
    ws.connect.argtypes = [c.c_size_t, c.c_void_p, c.c_int]
    ws.send.argtypes = [c.c_size_t, c.c_void_p, c.c_int, c.c_int]
    ws.recv.argtypes = [c.c_size_t, c.c_void_p, c.c_int, c.c_int]
    ws.closesocket.argtypes = [c.c_size_t]
    ws.setsockopt.argtypes = [c.c_size_t, c.c_int, c.c_int, c.c_void_p, c.c_int]
    class Address(c.Structure):
        _fields_ = [("family", c.c_ushort), ("path", c.c_char * 108)]
    encoded = os.fsencode(path)
    if len(encoded) >= 108:
        raise ValueError("Unix socket path exceeds 107 bytes")
    handle = ws.socket(1, 1, 0)
    if handle == c.c_size_t(-1).value:
        raise OSError(ws.WSAGetLastError(), "AF_UNIX socket unavailable")
    try:
        timeout = w.DWORD(120000)
        for option in (0x1005, 0x1006):
            ws.setsockopt(handle, 0xffff, option, c.byref(timeout), c.sizeof(timeout))
        address = Address(1, encoded)
        if ws.connect(handle, c.byref(address), c.sizeof(address)) != 0:
            raise OSError(ws.WSAGetLastError(), "Cannot connect to QuietKey")
        offset = 0
        while offset < len(payload):
            sent = ws.send(handle, payload[offset:], len(payload)-offset, 0)
            if sent <= 0:
                raise OSError(ws.WSAGetLastError(), "Socket send failed")
            offset += sent
        result = bytearray()
        buffer = c.create_string_buffer(65536)
        while len(result) <= 64 * 1024 * 1024:
            count = ws.recv(handle, buffer, len(buffer), 0)
            if count <= 0:
                break
            result.extend(buffer.raw[:count])
            if result.endswith(b"\n"):
                return json.loads(result)
        raise ValueError("Incomplete or oversized response")
    finally:
        ws.closesocket(handle)

def endpoint_path():
    if sys.platform == "win32":
        return Path(os.environ["LOCALAPPDATA"]) / "app.quietkey.recovered" / "socket.json"
    return Path(os.environ.get("XDG_DATA_HOME", str(Path.home() / ".local/share"))) / "app.quietkey.recovered" / "socket.json"

def call(command, request=None, endpoint=None):
    config = json.loads(Path(endpoint or endpoint_path()).read_text(encoding="utf-8"))
    payload = json.dumps({"token": config["token"], "command": command, "request": request}, ensure_ascii=False).encode() + b"\n"
    if len(payload) > 1048576:
        raise ValueError("Request exceeds 1 MiB")
    if sys.platform == "win32" and not hasattr(socket, "AF_UNIX"):
        return windows_exchange(config["path"], payload)
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as connection:
        connection.settimeout(120)
        connection.connect(config["path"])
        connection.sendall(payload)
        with connection.makefile("rb") as stream:
            result = stream.readline(64 * 1024 * 1024)
            if not result.endswith(b"\n"):
                raise ValueError("Incomplete or oversized response")
            return json.loads(result)

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", help="Native command name; see references/commands.md")
    parser.add_argument("--endpoint", type=Path, help="Override socket.json path")
    parser.add_argument("--request", action="store_true", help="Read request JSON from stdin")
    args = parser.parse_args()
    try:
        request = json.load(sys.stdin) if args.request else None
        response = call(args.command, request, args.endpoint)
        print(json.dumps(response, ensure_ascii=False, indent=2))
        return 0 if response.get("ok") else 1
    except (OSError, ValueError, KeyError) as error:
        print(json.dumps({"ok": False, "error": {"code": "CLIENT", "message": str(error)}}, ensure_ascii=False), file=sys.stderr)
        return 1

if __name__ == "__main__":
    raise SystemExit(main())

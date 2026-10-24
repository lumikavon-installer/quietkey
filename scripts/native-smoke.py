"""Native socket checks against an isolated development data directory, fictional data only."""
import importlib.util
import json
from pathlib import Path
import time
import ctypes
import socket
import os

root = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("quietkey_client", root / "skills/quietkey/scripts/quietkey.py")
client = importlib.util.module_from_spec(spec)
spec.loader.exec_module(client)
endpoint = root / "evidence/native-smoke/socket.json"
checks = []
def call(command, request=None):
    result = client.call(command, request, endpoint)
    assert result["ok"], (command, result)
    return result["result"]
def check(name, condition):
    assert condition, name
    checks.append(name)
    print("PASS", name, flush=True)

master = "Fictional native smoke master!2026"
status = call("get_status")
check("AF_UNIX status", isinstance(status["unlocked"], bool))
if status["exists"]:
    call("unlock_vault", {"masterPassword": master})
else:
    call("create_vault", {"name": "Native smoke fictional vault", "masterPassword": master})
snapshot = call("get_snapshot")
check("secret-free snapshot", all("password" not in e for e in snapshot["entries"]))
entry = {"id":"", "title":"Fictional socket mail", "username":"fake@example.invalid", "password":"FictionalClipboardOnly!", "url":"https://example.invalid", "notes":"Smoke fixture", "groupId":None,"favorite":False,"expiresAt":None}
snapshot = call("save_entry", {"entry":entry,"revision":snapshot["revision"]})
entry_id = snapshot["entries"][-1]["id"]
check("entry CRUD over socket", call("get_entry",{"id":entry_id})["title"] == entry["title"])
call("set_gesture", {"masterPassword":master,"pattern":"12369"})
call("lock_vault")
check("locked service denies snapshot", not client.call("get_snapshot", None, endpoint)["ok"])
check("wrong gesture rejected", not client.call("unlock_gesture", {"pattern":"14789"}, endpoint)["ok"])
check("correct gesture blocked after failure", not client.call("unlock_gesture", {"pattern":"12369"}, endpoint)["ok"])
call("unlock_vault", {"masterPassword":master})
call("lock_vault")
check("correct gesture unlocks", call("unlock_gesture", {"pattern":"12369"})["name"] == "Native smoke fictional vault")
preferences = call("get_preferences")
call("update_preferences", {**preferences,"language":"zh-CN"})
check("language saved", call("get_preferences")["language"] == "zh-CN")
call("update_preferences", {**preferences,"closeToTray":True})
call("window_action", {"action":"close"})
time.sleep(1)
check("close to tray keeps service and locks", call("get_status")["unlocked"] is False)
call("window_action", {"action":"show"})
call("unlock_vault", {"masterPassword":master})
snapshot = call("get_snapshot")
call("update_settings", {"settings":{**snapshot["settings"],"lockOnBlur":False,"clipboardSeconds":5},"revision":snapshot["revision"]})
call("copy_secret", {"entryId":entry_id,"field":"password"})
if os.name == "nt":
    user = ctypes.windll.user32
    kernel = ctypes.windll.kernel32
    kernel.GlobalLock.argtypes=[ctypes.c_void_p]
    kernel.GlobalLock.restype=ctypes.c_void_p
    kernel.GlobalUnlock.argtypes=[ctypes.c_void_p]
    user.GetClipboardData.argtypes=[ctypes.c_uint]
    user.GetClipboardData.restype=ctypes.c_void_p
    def clipboard():
        if not user.OpenClipboard(None):
            return None
        try:
            handle=user.GetClipboardData(13)
            if not handle: return ""
            pointer=kernel.GlobalLock(handle)
            try: return ctypes.wstring_at(pointer) if pointer else ""
            finally: kernel.GlobalUnlock(handle)
        finally: user.CloseClipboard()
    check("real clipboard receives password", clipboard() == entry["password"])
    time.sleep(6)
    check("password ignores shorter username TTL", clipboard() == entry["password"])
    time.sleep(25)
    check("password clears after 30 seconds", clipboard() != entry["password"])
call("remove_gesture")
call("delete_entry", {"id":entry_id,"revision":call("get_snapshot")["revision"]})
call("lock_vault")
(root / "evidence/native-smoke-results.json").write_text(json.dumps({"passed":checks},indent=2), encoding="utf-8")
print(f"Completed {len(checks)} native checks", flush=True)

"""Verify PIN and quick-search native commands using a dedicated fictional vault."""
import importlib.util
import json
import time
from pathlib import Path

root = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location(
    "quietkey_client", root / "skills/quietkey/scripts/quietkey.py"
)
client = importlib.util.module_from_spec(spec)
spec.loader.exec_module(client)
endpoint = root / "evidence/release-0.2.1-native/socket.json"
master = "Fictional release smoke master!2026"
pin = "482619"
checks = []


def call(command, request=None):
    response = client.call(command, request, endpoint)
    if not response.get("ok"):
        raise AssertionError(f"{command}: {response.get('error', {}).get('code')}")
    return response["result"]


def check(name, condition):
    assert condition, name
    checks.append(name)
    print("PASS", name, flush=True)


def open_quick_by_shortcut():
    if call("quick_status")["visible"]:
        call("quick_window", {"action": "hide"})
    print("Press the configured global quick-search shortcut in the test desktop.", flush=True)
    deadline = time.monotonic() + 30
    while time.monotonic() < deadline:
        if call("quick_status")["visible"]:
            return
        time.sleep(0.2)
    raise AssertionError("Quick search did not open with its keyboard shortcut")


status = call("get_status")
call("unlock_vault", {"masterPassword": master}) if status["exists"] else call(
    "create_vault", {"name": "Fictional release PIN vault", "masterPassword": master}
)
snapshot = call("get_snapshot")
if not snapshot["entries"]:
    snapshot = call("save_entry", {"revision": snapshot["revision"], "entry": {
        "id": "", "title": "Fictional release mail", "username": "smoke@example.invalid",
        "password": "FictionalClipboardOnly!", "url": "https://example.com",
        "notes": "Release smoke only", "groupId": None, "favorite": False, "expiresAt": None,
    }})
entry_id = snapshot["entries"][0]["id"]
call("set_pin", {"masterPassword": master, "pin": pin})
check("PIN enrollment selects PIN unlock", call("gesture_status")["pinEnabled"])
call("lock_vault")
check("Wrong PIN rejected", not client.call("unlock_pin", {"pin": "000000"}, endpoint)["ok"])
check("Correct PIN blocked after failure", not client.call("unlock_pin", {"pin": pin}, endpoint)["ok"])
call("unlock_vault", {"masterPassword": master})
call("lock_vault")
check("PIN unlock succeeds after master authentication", call("unlock_pin", {"pin": pin})["name"] == "Fictional release PIN vault")
call("lock_vault")
open_quick_by_shortcut()
check("Quick search requires authentication", not client.call("quick_search", {"query": "release"}, endpoint)["ok"])
call("quick_authenticate", {"pin": pin})
check("Quick PIN keeps main vault locked", not call("get_status")["unlocked"])
result = call("quick_search", {"query": "release"})
check("Quick search returns secret-free result", result["total"] == 1 and "password" not in result["entries"][0])
for field in ("password", "username", "url"):
    call("quick_copy", {"entryId": entry_id, "field": field})
    check(f"Quick copy {field}", True)
call("quick_window", {"action": "hide"})
open_quick_by_shortcut()
check("Reopening requires fresh authentication", not call("quick_status")["authenticated"])
print(json.dumps({"passed": len(checks), "entryId": entry_id}, ensure_ascii=False), flush=True)
(root / "evidence/release-0.2.1-native-results.json").write_text(
    json.dumps({"passed": checks}, indent=2), encoding="utf-8"
)

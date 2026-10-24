"""Read-only protocol checks for the isolated native development app."""
import importlib.util
import json
from pathlib import Path
root = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("client", root / "skills/quietkey/scripts/quietkey.py")
client = importlib.util.module_from_spec(spec)
spec.loader.exec_module(client)
endpoint = root / "evidence/native-smoke/socket.json"
config = json.loads(endpoint.read_text())
for payload, code in [
    ({"token":"wrong", "command":"get_status", "request":None}, "UNAUTHORIZED"),
    ({"token":config["token"], "command":"unknown", "request":None}, "UNKNOWN_COMMAND"),
    ({"token":config["token"], "command":"get_entry", "request":{"id":"nope"}}, "LOCKED"),
]:
    response = client.windows_exchange(config["path"], json.dumps(payload).encode()+b"\n")
    assert response["ok"] is False and response["error"]["code"] == code, response
    print("PASS", code)

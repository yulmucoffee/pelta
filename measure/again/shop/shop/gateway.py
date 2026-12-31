import json
import os
import urllib.request

URL = os.environ.get("GATEWAY", "https://gateway.example")


def post(path, body, timeout=5):
    """Raises TimeoutError when the gateway does not answer in time."""
    request = urllib.request.Request(URL + path, json.dumps(body).encode(), {"Content-Type": "application/json"})
    with urllib.request.urlopen(request, timeout=timeout) as answer:
        return json.load(answer)

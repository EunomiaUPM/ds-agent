"""The little the tutorial notebooks share; every request lives in the notebooks themselves.

Every step starts with `from tutorial import *`: the agents' addresses, `show` to print an
answer, `save`/`need` to pass values from one step to the next, and the demo backends that stand
in for real data sources.
"""

import json
import os
import socket
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

import requests

__all__ = [
    "json", "os", "time", "requests",
    "AUTHORITY", "CONSUMER", "PROVIDER",
    "INTERNAL_AUTHORITY", "INTERNAL_CONSUMER", "INTERNAL_PROVIDER",
    "JSON", "EUNOMIA_CONTEXT", "CATALOG_CONTEXT", "CONNECTOR_CONTEXT", "KEYSTORE_CONTEXT", "ODRL_CONTEXT",
    "show", "save", "need", "check_agents", "ensure_demo_servers",
]

# --- Addresses -----------------------------------------------------------------------------------

AUTHORITY = os.environ.get("AUTHORITY_URL", "http://127.0.0.1:1500")
CONSUMER = os.environ.get("CONSUMER_URL", "http://127.0.0.1:1100")
PROVIDER = os.environ.get("PROVIDER_URL", "http://127.0.0.1:1200")

# How the agents reach each other; differs from the above when they run inside Docker.
INTERNAL_AUTHORITY = os.environ.get("INTERNAL_AUTHORITY_URL", AUTHORITY)
INTERNAL_CONSUMER = os.environ.get("INTERNAL_CONSUMER_URL", CONSUMER)
INTERNAL_PROVIDER = os.environ.get("INTERNAL_PROVIDER_URL", PROVIDER)

JSON = {"Content-Type": "application/json"}

EUNOMIA_CONTEXT = "https://w3id.org/eunomia/v1/context.jsonld"
CATALOG_CONTEXT = "https://w3id.org/eunomia/v1/catalog-context.jsonld"
CONNECTOR_CONTEXT = "https://w3id.org/eunomia/v1/connector-context.jsonld"
KEYSTORE_CONTEXT = "https://w3id.org/eunomia/v1/keystore-context.jsonld"
ODRL_CONTEXT = "http://www.w3.org/ns/odrl.jsonld"


def show(response, ok=True, limit=2500):
    """Prints an HTTP answer as JSON, cut to `limit` characters (0: status only), and returns its body.

    With `ok` it raises unless the status is 2xx, so a broken step stops the notebook there.
    """
    try:
        body = response.json()
        text = json.dumps(body, indent=2, ensure_ascii=False)
    except ValueError:
        body = text = response.text
    print(f"HTTP {response.status_code} {response.request.method} {response.url}")
    if limit:
        print(text if len(text) <= limit else text[:limit] + f"\n... ({len(text) - limit} more characters)")
    if ok and not response.ok:
        raise RuntimeError(f"{response.request.method} {response.url} answered {response.status_code}")
    return body


def check_agents(*agents):
    """Raises with a clear message if any of the agents does not answer `/health`."""
    for name, url in agents:
        try:
            requests.get(f"{url}/health", timeout=3).raise_for_status()
            print(f"{name:9} {url}  up")
        except requests.RequestException as error:
            raise RuntimeError(f"{name} does not answer at {url}/health: start it first ({error})") from None


# --- Values one step leaves for the next ---------------------------------------------------------

STATE_FILE = Path(__file__).with_name(".tutorial-state.json")


def _read_state():
    return json.loads(STATE_FILE.read_text()) if STATE_FILE.exists() else {}


def save(step, **values):
    """Records what `step` leaves for the next steps, and forgets every later step.

    Later steps were built on the old values (a rerun of step 2 creates a new dataset), so they
    must run again.
    """
    state = {name: saved for name, saved in _read_state().items() if name < step}
    state[step] = values
    STATE_FILE.write_text(json.dumps(state, indent=2))
    print(f"\nSaved by {step} for the next steps: {', '.join(values)}")


def need(step):
    """What `step` left, or an error telling which notebook to run first."""
    state = _read_state()
    if step not in state:
        raise RuntimeError(f"Run {step}.ipynb first: this step uses what it leaves.")
    return state[step]


# --- Demo backends -------------------------------------------------------------------------------
# :8081 answers PULL reads, :8082 takes PUSH subscriptions and :1112 is the Consumer's PUSH sink.
# Each one also answers GET /_demo/subscriptions and /_demo/sink with what it received.

_subscriptions = []
_sink_events = []


class _DemoHandler(BaseHTTPRequestHandler):
    def log_message(self, fmt, *args):
        pass

    def _send_json(self, status, payload):
        raw = json.dumps(payload).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(raw)))
        self.end_headers()
        self.wfile.write(raw)

    def _read_json(self):
        length = int(self.headers.get("Content-Length") or 0)
        raw = self.rfile.read(length) if length else b""
        try:
            return json.loads(raw) if raw else {}
        except ValueError:
            return {"raw": raw.decode("utf-8", errors="replace")}

    def do_HEAD(self):
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.end_headers()

    def do_GET(self):
        if self.path == "/_demo/subscriptions":
            return self._send_json(200, _subscriptions)
        if self.path == "/_demo/sink":
            return self._send_json(200, _sink_events)
        self._send_json(200, {
            "dataset": "ecostars-hotel-sustainability",
            "path": self.path,
            "authHeaderPresent": bool(self.headers.get("Authorization")),
            "records": [
                {"hotel": "Madrid Central", "kwhPerNight": 14.2},
                {"hotel": "Atocha Suites", "kwhPerNight": 11.8},
            ],
        })

    def do_POST(self):
        body = self._read_json()
        if self.path.startswith("/subscriptions/subscribe"):
            sub_id = f"sub-{len(_subscriptions) + 1}"
            _subscriptions.append({"id": sub_id, "action": "subscribe", "body": body})
            self._send_json(200, {"data": {"ID": sub_id}, "subscription": body})
        elif self.path.startswith("/subscriptions/unsubscribe"):
            sub_id = self.path.rsplit("/", 1)[-1]
            _subscriptions.append({"id": sub_id, "action": "unsubscribe"})
            self._send_json(200, {"unsubscribed": sub_id})
        else:
            _sink_events.append({"path": self.path, "authorization": self.headers.get("Authorization"), "body": body})
            self._send_json(200, {"received": True, "count": len(_sink_events)})


def ensure_demo_servers(ports=(8081, 8082, 1112)):
    """Starts a demo server on each port that nothing listens on yet."""
    for port in ports:
        with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as probe:
            bound = probe.connect_ex(("127.0.0.1", port)) == 0
        if bound:
            if not isinstance(requests.get(f"http://127.0.0.1:{port}/_demo/sink").json(), list):
                print(f"Warning: :{port} is held by something other than this tutorial's demo server "
                      "(a kernel of the old notebooks?). Shut it down and run this cell again.")
            continue
        server = ThreadingHTTPServer(("127.0.0.1", port), _DemoHandler)
        threading.Thread(target=server.serve_forever, daemon=True).start()
    print("Demo backends: PULL source :8081, PUSH backend :8082, Consumer sink :1112")

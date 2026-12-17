#!/usr/bin/env python3
"""Lightweight local HTTP mock servers used by the tutorial notebooks.

Ports:
- 8081: Provider PULL data source (records hits in /_demo/reads and echoes sample records).
- 8082: Provider PUSH event source (/subscriptions/subscribe, /subscriptions/unsubscribe, /_demo/subscriptions).
- 1112: Consumer PUSH sink (collects received events, readable at /_demo/sink).
"""

import json
import socket
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PORTS = (8081, 8082, 1112)
PULL_READS = []
SUBSCRIPTIONS = []
SINK_EVENTS = []


class MockBackendHandler(BaseHTTPRequestHandler):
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
        if not raw:
            return {}
        try:
            return json.loads(raw)
        except ValueError:
            return {"raw": raw.decode("utf-8", errors="replace")}

    def do_HEAD(self):
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.end_headers()

    def do_GET(self):
        # Diagnostic endpoints used by notebooks to inspect what actually reached the mock servers.
        if self.path == "/_demo/reads":
            return self._send_json(200, PULL_READS)
        if self.path == "/_demo/subscriptions":
            return self._send_json(200, SUBSCRIPTIONS)
        if self.path == "/_demo/sink":
            return self._send_json(200, SINK_EVENTS)

        has_auth = bool(self.headers.get("Authorization"))
        PULL_READS.append({"path": self.path, "authHeaderPresent": has_auth})
        self._send_json(200, {
            "dataset": "ecostars-hotel-sustainability",
            "path": self.path,
            "authHeaderPresent": has_auth,
            "readNumber": len(PULL_READS),
            "records": [
                {"hotel": "Madrid Central", "kwhPerNight": 14.2},
                {"hotel": "Atocha Suites", "kwhPerNight": 11.8},
            ],
        })

    def do_POST(self):
        body = self._read_json()
        # Handle PUSH connector subscription lifecycle on :8082.
        if self.path.startswith("/subscriptions/subscribe"):
            sub_id = f"sub-{len(SUBSCRIPTIONS) + 1}"
            SUBSCRIPTIONS.append({"id": sub_id, "action": "subscribe", "body": body})
            return self._send_json(200, {"data": {"ID": sub_id}, "subscription": body})
        if self.path.startswith("/subscriptions/unsubscribe"):
            sub_id = self.path.rsplit("/", 1)[-1]
            SUBSCRIPTIONS.append({"id": sub_id, "action": "unsubscribe"})
            return self._send_json(200, {"unsubscribed": sub_id})

        # Store delivered PUSH payloads arriving at the Consumer sink (:1112).
        SINK_EVENTS.append({
            "path": self.path,
            "authorization": self.headers.get("Authorization"),
            "body": body,
        })
        self._send_json(200, {"received": True, "count": len(SINK_EVENTS)})


def start_servers():
    started = []
    for port in PORTS:
        # Skip binding if an earlier mock server instance already holds the port.
        with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as probe:
            if probe.connect_ex(("127.0.0.1", port)) == 0:
                print(f"Port {port} already in use, skipping.")
                continue
        server = ThreadingHTTPServer(("127.0.0.1", port), MockBackendHandler)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        started.append(port)
    if started:
        print(f"Mock backends listening on 127.0.0.1 ports: {started}")
    return started


if __name__ == "__main__":
    start_servers()
    try:
        while True:
            time.sleep(3600)
    except KeyboardInterrupt:
        pass

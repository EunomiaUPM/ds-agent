#!/usr/bin/env python3
"""QA Mock Backend: Data Plane upstream/sink, short-TTL OAuth2 token server, and Gaia-X Notary/Compliance."""

import json
import time
import uuid
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlparse

STATE = {
    "oauth_counter": 0,
    "oauth_token": "",
    "webhooks": {},
    "sink_events": [],
}


class Handler(BaseHTTPRequestHandler):
    def _send_json(self, code: int, payload: dict):
        raw = json.dumps(payload).encode("utf-8")
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(raw)))
        self.end_headers()
        self.wfile.write(raw)

    def _read_body(self) -> bytes:
        length = int(self.headers.get("Content-Length", "0"))
        return self.rfile.read(length) if length > 0 else b""

    def do_GET(self):
        parsed = urlparse(self.path)
        if parsed.path == "/health":
            return self._send_json(200, {"status": "ok"})
        if parsed.path == "/data/weather":
            return self._send_json(200, {"city": "Madrid", "tempC": 21.8, "ts": int(time.time())})
        if parsed.path == "/data/oauth-protected":
            auth = self.headers.get("Authorization", "")
            if STATE["oauth_token"] and auth == f"Bearer {STATE['oauth_token']}":
                return self._send_json(200, {"protected": True, "token": STATE["oauth_token"]})
            return self._send_json(401, {"error": "unauthorized"})
        if parsed.path == "/consumer-sink/events":
            return self._send_json(
                200, {"count": len(STATE["sink_events"]), "items": STATE["sink_events"]}
            )
        self._send_json(404, {"error": "not_found"})

    def do_POST(self):
        parsed = urlparse(self.path)
        raw = self._read_body()
        if parsed.path == "/oauth/token":
            form = parse_qs(raw.decode("utf-8"))
            if form.get("client_secret", [""])[0] != "qa-oauth-secret":
                return self._send_json(401, {"error": "invalid_client"})
            STATE["oauth_counter"] += 1
            STATE["oauth_token"] = f"qa-access-tok-{STATE['oauth_counter']}"
            return self._send_json(
                200,
                {
                    "access_token": STATE["oauth_token"],
                    "token_type": "Bearer",
                    "expires_in": 3,
                },
            )
        if parsed.path == "/webhooks":
            body = json.loads(raw or b"{}")
            sub_id = f"sub-{uuid.uuid4().hex[:8]}"
            STATE["webhooks"][sub_id] = body.get("callbackUrl") or body.get("callback")
            return self._send_json(201, {"id": sub_id})
        if parsed.path == "/consumer-sink/events":
            payload = json.loads(raw or b"{}")
            STATE["sink_events"].append(
                {
                    "headers": {k.lower(): v for k, v in self.headers.items()},
                    "payload": payload,
                }
            )
            return self._send_json(200, {"received": True})
        if parsed.path in ("/gaia/notary", "/gaia/notary/registrationNumberVC", "/gaia/compliance"):
            body = json.loads(raw or b"{}")
            return self._send_json(
                200,
                {
                    "@context": ["https://www.w3.org/ns/credentials/v2"],
                    "id": f"urn:uuid:{uuid.uuid4()}",
                    "type": ["VerifiableCredential", "gx:ComplianceCredential"],
                    "issuer": "did:web:mock-gaiax.qa",
                    "credentialSubject": body if isinstance(body, dict) else {"verified": True},
                },
            )
        self._send_json(404, {"error": "not_found"})

    def do_DELETE(self):
        parsed = urlparse(self.path)
        if parsed.path == "/consumer-sink/events":
            STATE["sink_events"].clear()
            return self._send_json(200, {"cleared": True})
        if parsed.path.startswith("/webhooks/"):
            sub_id = parsed.path.rsplit("/", 1)[-1]
            STATE["webhooks"].pop(sub_id, None)
            self.send_response(204)
            self.end_headers()
            return
        self._send_json(404, {"error": "not_found"})


if __name__ == "__main__":
    server = ThreadingHTTPServer(("0.0.0.0", 8080), Handler)
    server.serve_forever()

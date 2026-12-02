"""Auto-refreshing dashboard of Paseo agents: http://127.0.0.1:8790"""
import html
import json
import subprocess
import time
from http.server import BaseHTTPRequestHandler, HTTPServer

PASEO = r"C:\Users\karti\.local\bin\paseo.cmd"
WORKSPACE = "wks_0f421f28bc726a2e"
_cache = (0.0, "")


def fetch():
    out = subprocess.run([PASEO, "ls", "--json"], capture_output=True, text=True, timeout=20)
    data = json.loads(out.stdout)
    if isinstance(data, dict):  # shortcut: tolerate {"agents": [...]} wrapper, pin real shape when known
        data = data.get("agents", [])
    return [a for a in data if a.get("workspaceId") == WORKSPACE]


def table(title, agents, cls):
    rows = "".join(
        f"<tr class='{cls}'><td>{html.escape(str(a.get('name', '')))}</td>"
        f"<td>{html.escape(str(a.get('status', '')))}</td>"
        f"<td><code>{html.escape(str(a.get('id', '')))}</code></td></tr>"
        for a in agents
    ) or "<tr><td colspan=3>none</td></tr>"
    return f"<h2>{title} ({len(agents)})</h2><table><tr><th>Name</th><th>Status</th><th>ID</th></tr>{rows}</table>"


def page():
    global _cache
    if time.time() - _cache[0] < 5:
        return _cache[1]
    try:
        agents = fetch()
        run = [a for a in agents if str(a.get("status", "")).lower() == "running"]
        rest = [a for a in agents if a not in run]
        idle = [a for a in rest if str(a.get("status", "")).lower() != "closed"]
        closed = [a for a in rest if str(a.get("status", "")).lower() == "closed"]
        body = table("Running", run, "run") + table("Idle", idle, "") + table("Closed", closed, "closed")
    except Exception as e:
        body = f"<p style='color:red'>Error: {html.escape(repr(e))}</p>"
    doc = (
        "<!doctype html><meta charset=utf-8><meta http-equiv=refresh content=5>"
        "<title>Paseo agents</title><style>body{font-family:sans-serif;margin:2em}"
        "table{border-collapse:collapse;margin-bottom:1em}td,th{border:1px solid #ccc;padding:4px 10px;text-align:left}"
        ".run{background:#d4f8d4;font-weight:bold}.closed{color:#888}</style>"
        f"<h1>Paseo agents</h1>{body}"
    )
    _cache = (time.time(), doc)
    return doc


class H(BaseHTTPRequestHandler):
    def do_GET(self):
        b = page().encode()
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Length", str(len(b)))
        self.end_headers()
        self.wfile.write(b)

    def log_message(self, *a):
        pass


if __name__ == "__main__":
    HTTPServer(("127.0.0.1", 8790), H).serve_forever()

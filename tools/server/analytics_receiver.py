"""POST /analytics handler for the directory's BaseHTTPRequestHandler.

At the start of do_POST (before reading the request body):

    if self.path == "/analytics":
        return accept_report(self, "/var/lib/primitive/analytics.sqlite3")

The database directory must already exist and be writable by the service.
Only the latest report per observed IP/game port is retained. There is no
public player-list route. TLS stays in the existing directory service.
"""

import json
import math
import sqlite3
import time
from contextlib import closing


def valid(report):
    if not isinstance(report, dict):
        return False
    players = report.get("players")
    return (
        isinstance(players, list)
        and len(players) <= 4096
        and all(isinstance(name, str) and len(name) <= 256 for name in players)
        and type(report.get("port")) is int and 0 < report["port"] <= 65535
        and all(isinstance(report.get(k), str) and len(report[k]) <= 512
                for k in ("version", "server_name"))
        and all(type(report.get(k)) is int and 0 <= report[k] < 2**63
                for k in ("online", "peak_online", "tick_overruns", "uptime_seconds"))
        and report["online"] == len(players)
        and all(type(report.get(k)) in (int, float) and 0 <= report[k] <= 1e12
                and math.isfinite(report[k]) for k in ("tps", "busy_ms_per_tick"))
    )


def accept_report(handler, database):
    try:
        size = int(handler.headers.get("Content-Length", "0"))
        if not 0 < size <= 1024 * 1024:
            return handler.send_error(413)
        report = json.loads(handler.rfile.read(size))
        if not valid(report):
            return handler.send_error(400)
    except (ValueError, RecursionError):
        return handler.send_error(400)
    now = int(time.time())
    try:
        with closing(sqlite3.connect(database)) as db, db:
            db.execute("""CREATE TABLE IF NOT EXISTS servers (
                peer TEXT, port INTEGER, last_seen INTEGER, report TEXT,
                PRIMARY KEY (peer, port))""")
            db.execute("DELETE FROM servers WHERE last_seen < ?", (now - 86400,))
            db.execute("INSERT OR REPLACE INTO servers VALUES (?, ?, ?, ?)",
                       (handler.client_address[0], report["port"], now,
                        json.dumps(report, ensure_ascii=False)))
    except sqlite3.Error:
        return handler.send_error(503)
    handler.send_response(204)
    handler.end_headers()

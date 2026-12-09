#!/usr/bin/env python3
"""Test HLS fetch limits with a local HTTP server."""

import contextlib
import importlib.util
import io
import json
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import sys
import threading
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location("hls_id3_dump", Path(__file__).with_name("hls_id3_dump.py"))
dump = importlib.util.module_from_spec(spec)
spec.loader.exec_module(dump)


class Handler(BaseHTTPRequestHandler):
    routes = {}
    requests = []

    def do_GET(self):
        self.requests.append(self.path)
        status, headers, body = self.routes[self.path]
        self.send_response(status)
        for key, value in headers.items():
            self.send_header(key, value)
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, format, *args):
        pass


class FetchTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        cls.thread = threading.Thread(target=cls.server.serve_forever, daemon=True)
        cls.thread.start()
        cls.base = f"http://127.0.0.1:{cls.server.server_port}"

    @classmethod
    def tearDownClass(cls):
        cls.server.shutdown()
        cls.thread.join()
        cls.server.server_close()

    def setUp(self):
        Handler.routes = {}
        Handler.requests = []

    def route(self, path, body, status=200, headers=None):
        Handler.routes[path] = (status, headers or {}, body)

    def run_dump(self, url, playlist_limit=1024, segment_limit=1024):
        stdout, stderr = io.StringIO(), io.StringIO()
        with patch.object(sys, "argv", ["hls_id3_dump.py", url]), \
             patch.object(dump, "MAX_PLAYLIST_BYTES", playlist_limit), \
             patch.object(dump, "MAX_SEGMENT_BYTES", segment_limit), \
             contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
            status = dump.main()
        return status, stdout.getvalue(), stderr.getvalue()

    def assert_refused(self, url, named_url, cause, **limits):
        status, _, stderr = self.run_dump(url, **limits)
        self.assertEqual(status, 2)
        self.assertEqual(len(stderr.splitlines()), 1)
        self.assertIn(named_url, stderr)
        self.assertIn(cause, stderr)

    def test_file_playlist_is_not_read(self):
        with patch("builtins.open", side_effect=AssertionError("file read")):
            self.assert_refused("file:///etc/hostname", "file:///etc/hostname", "scheme")
        self.assertEqual(Handler.requests, [])

    def test_file_segment_is_refused(self):
        self.route("/media", b"#EXTM3U\nfile:///etc/hostname\n")
        self.assert_refused(self.base + "/media", "file:///etc/hostname", "scheme")

    def test_file_redirect_is_refused(self):
        self.route("/redirect", b"", 302, {"Location": "file:///etc/hostname"})
        self.assert_refused(self.base + "/redirect", "file:///etc/hostname", "scheme")

    def test_playlist_size_limit(self):
        self.route("/large", b"x" * 17)
        self.assert_refused(self.base + "/large", self.base + "/large", "exceeds", playlist_limit=16)

    def test_segment_size_limit(self):
        self.route("/media", b"#EXTM3U\n/segment\n")
        self.route("/segment", b"x" * 17)
        self.assert_refused(self.base + "/media", self.base + "/segment", "exceeds", segment_limit=16)

    def test_second_master_is_refused(self):
        self.route("/master", b"#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1\n/second\n")
        self.route("/second", b"#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1\n/media\n")
        self.assert_refused(self.base + "/master", self.base + "/media", "limit")
        self.assertEqual(Handler.requests, ["/master", "/second"])

    def test_playlist_loop_is_refused(self):
        self.route("/master", b"#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1\n/master\n")
        self.assert_refused(self.base + "/master", self.base + "/master", "already read")
        self.assertEqual(Handler.requests, ["/master"])

    def test_master_and_media_playlist_succeed(self):
        self.route("/master", b"#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1\n/media\n")
        self.route("/media", b"#EXTM3U\n/segment.ts\n")
        self.route("/segment.ts", b"\x47\x1f\xff\x10" + b"\xff" * 184)
        status, stdout, stderr = self.run_dump(self.base + "/master")
        self.assertEqual(status, 0)
        self.assertEqual(json.loads(stdout), {"segment": "segment.ts", "id3_pid": None})
        self.assertEqual(stderr, "")


if __name__ == "__main__":
    unittest.main()

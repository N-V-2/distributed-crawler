import http.server, sys, time

DELAY = float(sys.argv[1]) if len(sys.argv) > 1 else 0.15


class Slow(http.server.SimpleHTTPRequestHandler):
    def do_GET(self):
        time.sleep(DELAY)
        super().do_GET()


print(f"serving . on :8000 with {DELAY}s delay per request", flush=True)
http.server.ThreadingHTTPServer(("0.0.0.0", 8000), Slow).serve_forever()

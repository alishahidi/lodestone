"""A pretend GitHub for try-release.sh. Arguments: the folder, the new tag, the old tag.

It prints two ports: the first knows only the old release, the second has the new one too.
"""
import http.server
import json
import pathlib
import sys
import threading

root, new, old = pathlib.Path(sys.argv[1]), sys.argv[2], sys.argv[3]


def serve(tags):
    class Handler(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            base = f"http://127.0.0.1:{self.server.server_port}/download"
            parts = self.path.split("/")
            if self.path.startswith("/repos/alishahidi/lodestone/releases?"):
                body = json.dumps(
                    [{"assets": [{"browser_download_url": f"{base}/{t}/{f.name}"} for f in (root / t).iterdir()]} for t in tags]
                ).encode()
            elif len(parts) == 4 and parts[2] in tags and (root / parts[2] / parts[3]).is_file():
                body = (root / parts[2] / parts[3]).read_bytes()
            else:
                self.send_error(404)
                return
            self.send_response(200)
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def log_message(self, *_):
            pass

    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    threading.Thread(target=server.serve_forever).start()
    return server.server_port


print(serve([old]), serve([new, old]), flush=True)

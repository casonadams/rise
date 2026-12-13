"""Launch a local copy of Rise with the Python standard library."""

import argparse
import errno
import webbrowser
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path


class GameFiles(SimpleHTTPRequestHandler):
    extensions_map = {
        **SimpleHTTPRequestHandler.extensions_map,
        ".js": "text/javascript",
        ".mjs": "text/javascript",
        ".wasm": "application/wasm",
        ".webmanifest": "application/manifest+json",
        ".webp": "image/webp",
    }


def main():
    parser = argparse.ArgumentParser(description="Play Rise in your browser.")
    parser.add_argument("--port", type=int, default=4173)
    parser.add_argument("--no-browser", action="store_true")
    args = parser.parse_args()
    root = Path(__file__).resolve().parent / "web"
    if not (root / "rise/index.html").is_file():
        parser.error("Extract the complete Rise archive before starting the game.")
    if not 1 <= args.port <= 65535:
        parser.error("Choose a port from 1 to 65535.")
    url = f"http://127.0.0.1:{args.port}/rise/"
    handler = partial(GameFiles, directory=str(root))
    try:
        server = ThreadingHTTPServer(("127.0.0.1", args.port), handler)
    except OSError as error:
        if error.errno != errno.EADDRINUSE:
            raise
        parser.error(
            f"Port {args.port} is in use. If Rise is already running, open {url} "
            "Otherwise close the program using that port and try again."
        )
    with server:
        print(f"Play Rise at {url}", flush=True)
        print("Keep this window open while playing. Press Ctrl+C here to stop.")
        if not args.no_browser and not webbrowser.open_new_tab(url):
            print("Open the link above in your browser.")
        try:
            server.serve_forever()
        except KeyboardInterrupt:
            print("Rise has stopped.")


if __name__ == "__main__":
    main()

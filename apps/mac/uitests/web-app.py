"""The running app of the `capture` project: a shop of three pages behind a
sign-in, for the tests that capture screens from it.

    web-app.py FILE     writes the port it chose to FILE
"""
import http.server
import sys

STYLE = """
:root { --color-accent: #0a5fd6; --color-line: #d0d0d5; --space-md: 16px }
@media (prefers-color-scheme: dark) { :root { --color-line: #3a3a40 } }
* { box-sizing: border-box }
body { margin: 0; font: 16px/24px -apple-system, sans-serif; color: #1c1c1e; background: #fff }
header { display: flex; justify-content: space-between; padding: 12px 16px; border-bottom: 1px solid var(--color-line) }
main { display: flex; flex-direction: column; gap: var(--space-md); padding: 16px }
h1 { margin: 0; font-size: 28px; line-height: 34px }
a { color: var(--color-accent) }
label { display: block } input { font: inherit; width: 100%; padding: 10px 12px; border: 1px solid #767680; border-radius: 8px }
button { font: inherit; font-weight: 600; color: #fff; background: var(--color-accent); border: 0; border-radius: 12px; padding: 12px 16px }
.card { padding: 16px; border: 1px solid var(--color-line); border-radius: 12px; box-shadow: 0 1px 3px #0003 }
.pale { color: #bbb }
@media (min-width: 768px) { main { padding: 32px } }
"""
HEADER = "<header><strong>Shop</strong><nav aria-label=Main><a href=/cart>Cart</a> <a href=/orders/7 target=_blank>Order 7</a></nav></header>"
SIGN_IN = """<main><h1>Sign in</h1><form method=post action=/login>
<label>Email <input name=email></label><label>Password <input name=password type=password></label>
<button>Sign in</button></form></main>"""
PAGES = {
    "/": "<main><h1>Home</h1></main>",
    "/cart": "<main><h1>Your cart</h1><div class=card>Oak chair</div><span class=pale>Free returns</span><button>Pay now</button></main>",
    "/orders/7": "<main><h1>Order 7</h1><p style='margin:0'>On its way</p></main>",
}


class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def answer(self, body, code=200, **headers):
        page = f"<!doctype html><html lang=en><title>Shop</title><style>{STYLE}</style><body>{body}</body></html>".encode()
        self.send_response(code)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Length", str(len(page)))
        for name, value in headers.items():
            self.send_header(name.replace("_", "-"), value)
        self.end_headers()
        self.wfile.write(page)

    def do_POST(self):
        self.rfile.read(int(self.headers.get("Content-Length") or 0))
        self.answer("", 303, Location="/", Set_Cookie="in=1; Path=/")

    def do_GET(self):
        path = self.path.split("?")[0]
        if path == "/login":
            return self.answer(SIGN_IN)
        if "in=1" not in (self.headers.get("Cookie") or ""):
            return self.answer("", 303, Location="/login")
        if path in PAGES:
            return self.answer(HEADER + PAGES[path])
        return self.answer("<main>Not found</main>", 404)


server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
with open(sys.argv[1], "w") as file:
    file.write(str(server.server_port))
server.serve_forever()

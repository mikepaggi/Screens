"""The running app of the `capture` and `late` projects: a shop behind a
sign-in, for the tests that capture screens from it. Its data can come late, it
can find out late that nobody is signed in, and it can sign in through another
site: this same server, by its number instead of its name.

    web-app.py FILE     writes the port it chose to FILE
"""
import http.server
import sys
import time
import urllib.parse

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
<button>Sign in</button></form>
<a href=/sso>Sign in with Badge</a> <button id=popup onclick="window.open('/sso?popup=1', 'badge', 'width=400,height=500')">Badge in a window</button>
<script>addEventListener('message', (e) => { if (e.data === 'signed in') location = '/' })</script></main>"""
# The other site's own page. It sends the person back with a code.
BADGE = "<main><h1>Badge</h1><form action=/badge/allow><input type=hidden name=back value='{back}'><button>Allow Shop</button></form></main>"
# Data that comes after the page, like in an app that draws itself. With a web
# component that shows other words than it has, and something that is closed.
SLOW = """<main id=main><h1>Stock</h1><p id=stock>Loading stock</p>
<p>Counted <x-ago>2026-12-29</x-ago></p><details><summary>Filter</summary><p>By kind of wood</p></details></main><script>
customElements.define('x-ago', class extends HTMLElement {
  connectedCallback() { this.attachShadow({ mode: 'open' }).textContent = 'two days ago' }
})
fetch('/api/stock').then((r) => r.text()).then((t) => { stock.textContent = t })</script>"""
# Its sign-in ran out, which it hears from its data.
EXPIRED = """<main><h1>Account</h1><p>Loading account</p></main><script>
fetch('/api/account').then((r) => { if (r.status === 401) location = '/login' })</script>"""
PAGES = {
    "/": "<main><h1>Home</h1></main>",
    "/cart": "<main><h1>Your cart</h1><div class=card>Oak chair</div><span class=pale>Free returns</span><button>Pay now</button></main>",
    "/orders/7": "<main><h1>Order 7</h1><p style='margin:0'>On its way</p></main>",
    "/stock": SLOW,
    "/account": EXPIRED,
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

    def answer_text(self, text):
        self.send_response(200)
        self.send_header("Content-Type", "text/plain")
        self.send_header("Content-Length", str(len(text)))
        self.end_headers()
        self.wfile.write(text.encode())

    def do_POST(self):
        self.rfile.read(int(self.headers.get("Content-Length") or 0))
        self.answer("", 303, Location="/", Set_Cookie="in=1; Path=/")

    def do_GET(self):
        path, _, query = self.path.partition("?")
        query = dict(urllib.parse.parse_qsl(query))
        if path == "/login":
            return self.answer(SIGN_IN)
        port = self.server.server_port
        if path == "/sso":
            back = f"http://localhost:{port}/sso/back" + ("?popup=1" if "popup" in query else "")
            return self.answer("", 303, Location=f"http://127.0.0.1:{port}/badge?" + urllib.parse.urlencode({"back": back}))
        if path == "/badge":
            return self.answer(BADGE.format(back=query["back"]))
        if path == "/badge/allow":
            return self.answer("", 303, Location=query["back"])
        if path == "/sso/back":
            if "popup" in query:
                done = "<script>opener.postMessage('signed in', '*'); close()</script>"
                return self.answer(done, Set_Cookie="in=1; Path=/")
            return self.answer("", 303, Location="/", Set_Cookie="in=1; Path=/")
        if path.startswith("/api/"):
            time.sleep(2.5)
            return self.answer("", 401) if path == "/api/account" else self.answer_text("Twelve oak chairs")
        if "in=1" not in (self.headers.get("Cookie") or ""):
            return self.answer("", 303, Location="/login")
        if path in PAGES:
            return self.answer(HEADER + PAGES[path])
        return self.answer("<main>Not found</main>", 404)


server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
with open(sys.argv[1], "w") as file:
    file.write(str(server.server_port))
server.serve_forever()

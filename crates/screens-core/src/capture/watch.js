// Runs in a page before its own scripts, in the page's own world, so that a
// capture can tell when what the page asked for has come. `__screensQuiet()` is
// for how many milliseconds nothing has changed, or 0 while something is on its way.
(() => {
  const began = new Set();
  let changed = performance.now();
  const start = () => {
    const one = { at: performance.now() };
    began.add(one);
    return () => {
      if (began.delete(one)) changed = performance.now();
    };
  };

  const { fetch } = window;
  window.fetch = function (...args) {
    const end = start();
    const reply = fetch.apply(this, args);
    reply.then(end, end);
    return reply;
  };
  const { send } = XMLHttpRequest.prototype;
  XMLHttpRequest.prototype.send = function (...args) {
    const end = start();
    this.addEventListener("loadend", end, { once: true });
    try {
      return send.apply(this, args);
    } catch (error) {
      end();
      throw error;
    }
  };
  new MutationObserver(() => { changed = performance.now(); })
    .observe(document, { childList: true, subtree: true, characterData: true });

  Object.defineProperty(window, "__screensQuiet", {
    value: () => {
      const now = performance.now();
      // One that stays open, to hear of news, never ends.
      const waits = [...began].some((one) => now - one.at < 10000);
      return waits || document.readyState !== "complete" ? 0 : now - changed;
    },
  });
})();

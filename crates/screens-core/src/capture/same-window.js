(() => {
  const { open } = window;
  // There are no other windows, such as one to sign in with another site. It
  // opens here instead: once it is done, the person can open the app again.
  window.open = function (url, ...rest) {
    if (!url || !navigator.userActivation?.isActive) return open.call(this, url, ...rest);
    location.href = new URL(url, document.baseURI).href;
    return null;
  };
})();

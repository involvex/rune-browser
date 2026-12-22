(function () {
  var ext = window.__runeCurrent || { id: "hello", storage: {} };
  var seen = (ext.storage && ext.storage.seen) || 0;
  seen += 1;
  document.documentElement.setAttribute("data-rune-hello", String(seen));
  if (window.chrome && window.chrome.webview && window.chrome.webview.postMessage) {
    window.chrome.webview.postMessage({
      rune: { op: "storage.set", id: ext.id, data: { seen: seen } }
    });
  }
})();

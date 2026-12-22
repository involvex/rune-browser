(function () {
  var ext = window.__runeCurrent || { id: "actions", storage: {} };
  var marked = (ext.storage && ext.storage.marked) || 0;
  marked += 1;
  document.documentElement.setAttribute("data-rune-action", String(marked));
  if (window.chrome && window.chrome.webview && window.chrome.webview.postMessage) {
    window.chrome.webview.postMessage({
      rune: { op: "storage.set", id: ext.id, data: { marked: marked } }
    });
  }
})();

(function () {
  var links = document.querySelectorAll("a[href]");
  for (var i = 0; i < links.length; i++) {
    var href = links[i].getAttribute("href") || "";
    if (href.indexOf("https://example.com/") === 0) {
      links[i].setAttribute("href", href.replace("https://example.com/", "https://example.org/"));
    }
  }
})();

(function () {
  var nodes = document.querySelectorAll(".rune-hide-me, [data-rune-hide]");
  for (var i = 0; i < nodes.length; i++) {
    nodes[i].setAttribute("hidden", "hidden");
  }
})();

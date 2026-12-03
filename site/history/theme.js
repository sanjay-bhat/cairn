// Before anything is drawn: the same light or dark choice as the home page (the visitor's,
// else the time of day), and a mark that scripts run. A file of its own, not a script in
// the page, so the History pages' Content-Security-Policy can refuse every inline script.
(function () {
  var root = document.documentElement;
  root.classList.add("js");
  try {
    var saved = localStorage.getItem("cairn-theme");
    var hour = new Date().getHours();
    root.dataset.theme = saved || (hour >= 5 && hour < 17 ? "light" : "dark");
  } catch (e) {
    root.dataset.theme = "dark";
  }
})();

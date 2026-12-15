// Navis: small behaviours on top of server-rendered pages. Everything works
// without this script; it only makes the panel nicer to use.
//
// The files of this directory are joined into one, navis.js, when the crate is built, in the
// order `navis/build.rs` gives. This one comes first.

// Loaded in the head without defer, so this part runs before the first paint: the page
// never flashes a theme or sidebar other than the one the user chose. The server draws the
// page in the theme and density the user picked; only "as the system says" needs the browser.
(function () {
  "use strict";

  var root = document.documentElement;
  // Styles that only make sense with this file running, such as the column manager's grip.
  root.setAttribute("data-script", "");
  if (root.dataset.userTheme === "system" && matchMedia("(prefers-color-scheme: dark)").matches) root.dataset.theme = "dark";
  // A picture in a cell whose file is gone gives its place to the tile under it. Listening from
  // the start, as pictures load before the rest of this script.
  document.addEventListener("error", function (event) {
    if (event.target.matches && event.target.matches(".nv-picture > img")) event.target.hidden = true;
  }, true);
  // The sidebar as the user left it, when the panel lets them fold it.
  var sidebar = localStorage.getItem("nv-sidebar");
  if (sidebar === "collapsed" && root.dataset.sidebarMode === "rail") root.dataset.sidebar = "collapsed";
  if (sidebar === "collapsed" && root.dataset.sidebarMode === "hidden") root.dataset.sidebar = "hidden";
})();

// The rest waits for the page, and for htmx and idiomorph, which load deferred. Every other file
// is one function, `NavisParts.push(function tables(nv) { … })`: they run in their order when the
// page is ready, and a file loaded later, for what only some pages have, runs as it arrives.
// `nv` is what the files share: a file puts there the functions others call.
(function () {
  "use strict";

  var nv = { parts: {} };
  function start(part) {
    if (nv.parts[part.name]) return;
    nv.parts[part.name] = true;
    part(nv);
  }
  var waiting = [];
  window.NavisParts = waiting;
  document.addEventListener("DOMContentLoaded", function () {
    window.NavisParts = { push: start };
    waiting.forEach(start);
  });
})();

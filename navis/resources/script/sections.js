// Folding sections, and messages the user can close.
NavisParts.push(function sections(nv) {
  "use strict";

  // For the other files.
  nv.restoreFolds = restoreFolds;

  // Folding: plain <details>. One with `data-persist` opens or closes as the user last left
  // it in this browser, under that key.
  function restoreFolds(scope) {
    scope.querySelectorAll("details[data-persist]").forEach(function (details) {
      var saved = nv.recall("localStorage", details.dataset.persist);
      if (saved) details.open = saved === "open";
    });
  }

  // `toggle` doesn't bubble: caught while capturing.
  document.addEventListener("toggle", function (event) {
    var details = event.target;
    if (details.tagName !== "DETAILS" || !details.dataset.persist) return;
    nv.remember("localStorage", details.dataset.persist, details.open ? "open" : "closed");
  }, true);
  document.addEventListener("htmx:afterSettle", function (event) {
    if (!nv.isPageSwap(event)) restoreFolds(event.detail.elt);
  });

  // A message the user can close, such as a callout, goes for this page view. Without the
  // script its `<details>` closes instead.
  document.addEventListener("click", function (event) {
    var button = event.target.closest && event.target.closest("[data-dismiss]");
    if (!button) return;
    var message = button.closest("[data-dismissible]");
    if (!message) return;
    event.preventDefault();
    message.remove();
  });
});

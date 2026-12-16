(function () {
  "use strict";

  function count(input) {
    input.parentElement.querySelector("output").value = input.maxLength - input.value.length;
  }

  function setUp(root) {
    root.querySelectorAll("[data-activity-counted] input").forEach(count);
  }

  setUp(document);
  document.addEventListener("navis:ready", function (event) { setUp(event.detail.root); });
  document.addEventListener("input", function (event) {
    if (event.target.closest("[data-activity-counted]")) count(event.target);
  });
})();

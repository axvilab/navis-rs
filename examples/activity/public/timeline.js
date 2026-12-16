(function () {
  "use strict";
  var SHOWN = 3;

  function setUp(root) {
    root.querySelectorAll("[data-activity-timeline]").forEach(function (timeline) {
      if (timeline.dataset.ready) return;
      timeline.dataset.ready = "true";
      var earlier = Array.from(timeline.querySelectorAll("li")).slice(SHOWN);
      var button = timeline.querySelector("button");
      earlier.forEach(function (change) { change.hidden = true; });
      button.hidden = earlier.length === 0;
      button.addEventListener("click", function () {
        earlier.forEach(function (change) { change.hidden = false; });
        button.hidden = true;
      });
    });
  }

  setUp(document);
  document.addEventListener("navis:ready", function (event) { setUp(event.detail.root); });
})();

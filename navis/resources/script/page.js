// Setting up a page, after a full load or an SPA link. The last file: the others are ready.
NavisParts.push(function page(nv) {
  "use strict";

  // The component reference's filter: shows the components whose name has the text.
  document.addEventListener("input", function (event) {
    if (!event.target.matches || !event.target.matches("[data-reference-filter]")) return;
    var text = event.target.value.trim().toLowerCase();
    var shown = 0;
    document.querySelectorAll("[data-reference-name]").forEach(function (element) {
      var match = element.dataset.referenceName.toLowerCase().indexOf(text) !== -1;
      element.hidden = !match;
      if (match && element.tagName === "LI") shown += 1;
    });
    document.querySelectorAll(".nv-reference-toc-section").forEach(function (section) {
      section.hidden = !section.querySelector("li:not([hidden])");
    });
    document.querySelectorAll("[data-reference-group]").forEach(function (heading) {
      var next = heading.nextElementSibling;
      var any = false;
      while (next && !next.hasAttribute("data-reference-group")) {
        if (!next.hidden) any = true;
        next = next.nextElementSibling;
      }
      heading.hidden = !any;
    });
    var none = document.querySelector(".nv-reference-none");
    if (none) none.hidden = shown > 0;
  });

  // What a new page needs, after a full load or an SPA link.
  function pageReady() {
    nv.syncSidebar();
    nv.setUpDropdowns(document);
    nv.showKeyHints(document);
    document.querySelectorAll("textarea[data-autosize]").forEach(nv.autosize);
    document.querySelectorAll("dialog[data-open-on-load]").forEach(function (dialog) {
      nv.openModal(dialog.id);
    });
    nv.applyTheme();
    nv.showDensity();
    nv.restoreFolds(document);
    nv.applyAllColumns();
    nv.setUpSelects();
    nv.setUpCalendars();
    nv.setUpSearch();
    nv.loadParts();
    nv.ready(document);
    (nv.readJson("nv-flashed-notifications") || []).forEach(nv.notify);
    (nv.readJson("nv-sent-notifications") || []).forEach(nv.notify);
  }

  pageReady();
  nv.restoreSidebarScroll();

  document.addEventListener("htmx:afterSettle", function (event) {
    if (nv.isPageSwap(event)) {
      nv.openDrawer(false);
      nv.hideTooltip();
      pageReady();
      nv.reopenMenus();
    }
  });

  document.addEventListener("htmx:afterSettle", function (event) {
    if (nv.isPageSwap(event)) return;
    var root = event.detail.elt || document;
    nv.loadParts(root);
    nv.ready(root);
  });

  window.addEventListener("resize", nv.watchCuts);
  document.addEventListener("htmx:afterSettle", nv.watchCuts);
  nv.watchCuts();

  window.Navis = {
    notify: nv.notify,
    openModal: function (id) { nv.openModal(id); },
    closeModal: function (id) { nv.closeModal(document.getElementById(id)); },
  };
});

// Setting up a page, after a full load or an SPA link. The last file: the others are ready.
NavisParts.push(function page(nv) {
  "use strict";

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

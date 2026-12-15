// Requests: forms being sent, what HTMX is told, a list loading, links that change the page.
NavisParts.push(function requests(nv) {
  "use strict";

  var root = document.documentElement;

  // A form being sent: its submit button shows a spinner, and pressing it again does
  // nothing until the answer comes (HTMX) or the page leaves.
  document.addEventListener("submit", function (event) {
    var form = event.target;
    if (form.hasAttribute("data-submitting")) {
      event.preventDefault();
      event.stopImmediatePropagation();
      return;
    }
    form.setAttribute("data-submitting", "");
    var button = event.submitter || form.querySelector('[type="submit"]');
    // Enter presses the form's unseen button: the one people see turns.
    if (button && button.classList.contains("nv-visually-hidden")) button = form.querySelector('.nv-form-actions [type="submit"]') || button;
    if (button) {
      button.classList.add("is-submitting");
      button.setAttribute("aria-busy", "true");
    }
    // A form that leaves the page as it is (a download, a request that never ends)
    // is ready again after a while.
    setTimeout(function () { formSent(form); }, 10000);
  }, true);

  function formSent(form) {
    if (!form || !form.hasAttribute("data-submitting")) return;
    form.removeAttribute("data-submitting");
    // Its buttons, inside it or tied to it from elsewhere with `form="…"`.
    Array.prototype.filter.call(document.querySelectorAll(".is-submitting"), function (button) {
      return button.form === form || form.contains(button);
    }).forEach(function (button) {
      button.classList.remove("is-submitting");
      button.removeAttribute("aria-busy");
    });
  }

  // A table that asks for it scrolls back to its top when another page opens from its
  // pager, so the user starts reading the new page from the start.
  document.addEventListener("htmx:afterSettle", function (event) {
    var source = event.detail.requestConfig && event.detail.requestConfig.elt;
    if (!source || !source.closest || !source.closest(".nv-pages")) return;
    var list = document.getElementById(event.detail.target && event.detail.target.id);
    var pager = list && list.querySelector(".nv-pagination[data-scroll-to-top]");
    if (!pager) return;
    var top = list.getBoundingClientRect().top;
    if (top < 0) list.scrollIntoView({ block: "start", behavior: window.matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth" });
  });

  // A table reloading by itself waits while nobody would see it, or while the user is
  // in a menu, a dialog or the search field.
  document.addEventListener("htmx:beforeRequest", function (event) {
    if (!event.detail.elt.hasAttribute("data-poll")) return;
    var busy = document.visibilityState !== "visible"
      || document.querySelector("[data-dropdown].is-open")
      || document.querySelector("dialog[open]")
      || document.querySelector("#nv-list .htmx-request");
    if (busy) event.preventDefault();
  });

  // An answer that goes on to another page: the form stays busy until that page is in, which
  // takes the mark away, so a second click meanwhile doesn't send it again.
  function goesOn(xhr) {
    try {
      return JSON.parse(xhr.getResponseHeader("HX-Location")).target === "body";
    } catch (error) {
      return false;
    }
  }

  document.addEventListener("htmx:afterRequest", function (event) {
    if (event.detail.successful && goesOn(event.detail.xhr)) return;
    formSent(event.detail.elt.closest && event.detail.elt.closest("form"));
  });
  // A page brought back with the Back button shows its forms ready again.
  window.addEventListener("pageshow", function () {
    document.querySelectorAll("form[data-submitting]").forEach(formSent);
  });

  // HTMX swaps the list by morphing. A section the user folded or opened stays so: the
  // morph leaves a <details> element's `open` alone. An open menu keeps its place in the
  // window and, in the filter menu, the form it shows, until the swap is settled.
  if (window.Idiomorph) {
    window.Idiomorph.defaults.callbacks.beforeAttributeUpdated = function (name, element) {
      if (name === "class" && element.matches("[data-dropdown], [data-filter-menu]")) return false;
      if (name === "style" && element.matches("[data-dropdown-panel]")) return false;
      return !(name === "open" && element.tagName === "DETAILS");
    };
  }

  // A morph never overwrites what the user is typing in the field they are in (the
  // list's search box while its results arrive). Set here once, because a morph's
  // options written in the markup (`morph:{…}`) are read with eval, which the
  // panel's policy forbids.
  if (window.Idiomorph) window.Idiomorph.defaults.ignoreActiveValue = true;
  // That setting also keeps the focused element's content as it was, so a pressed
  // button would keep its old label: only a field being typed in stays focused.
  document.addEventListener("htmx:beforeSwap", function (event) {
    if (nv.isLive(event.detail.target)) return; // It keeps the focus: live.js.
    var active = document.activeElement;
    if (active && active !== document.body && !active.matches("input, textarea, select")) active.blur();
  });

  // A form sent back with what is wrong (422) is shown like any page; other errors
  // are not swapped in, as HTMX does by default.
  if (window.htmx) {
    window.htmx.config.responseHandling = [
      { code: "204", swap: false },
      { code: "[23]..", swap: true },
      { code: "422", swap: true },
      { code: "[45]..", swap: false, error: true },
      { code: "...", swap: true },
    ];
  }

  // HTMX never runs code from attributes (`hx-on`, `js:` values, trigger filters):
  // markup that slipped into a page cannot turn into script through it.
  if (window.htmx) window.htmx.config.allowEval = false;

  // HTMX requests carry the CSRF token the server checks; list requests leave empty
  // fields out, so a cleared search does not linger in the address as `search=`.
  document.addEventListener("htmx:configRequest", function (event) {
    if (event.detail.verb === "get") {
      var parameters = event.detail.parameters;
      Object.keys(parameters).forEach(function (name) {
        if (parameters[name] === "") delete parameters[name];
      });
    }
    // The body carries the current token: SPA links replace the body, not the head.
    var meta = document.querySelector('meta[name="csrf-token"]');
    var token = document.body.dataset.csrf || (meta && meta.content);
    if (token) event.detail.headers["X-CSRF-Token"] = token;
  });

  // A list loading: busy for screen readers at once; dimmed, with a spinner in the
  // search field that asked, only when the answer takes a moment, so quick ones do
  // not flicker.
  var LOADING_DELAY = 150;

  document.addEventListener("htmx:beforeRequest", function (event) {
    var list = event.detail.elt && event.detail.elt.closest && event.detail.elt.closest(".nv-list");
    if (!list) return;
    list.setAttribute("aria-busy", "true");
    // The search form sends the search; its box shows the spinner.
    var elt = event.detail.elt;
    var field = elt.closest(".nv-search-field") || (elt.matches("[role=search]") ? elt.querySelector(".nv-search-field") : null);
    clearTimeout(list.loadingTimer);
    list.loadingTimer = setTimeout(function () {
      list.classList.add("is-loading");
      if (field) field.classList.add("is-searching");
    }, LOADING_DELAY);
  });

  document.addEventListener("htmx:afterRequest", function (event) {
    var list = event.detail.elt && event.detail.elt.closest && event.detail.elt.closest(".nv-list");
    // After a swap the list is a new element: settle the one now on the page.
    [list, document.getElementById("nv-list")].forEach(function (each) {
      if (!each) return;
      clearTimeout(each.loadingTimer);
      each.removeAttribute("aria-busy");
      each.classList.remove("is-loading");
      each.querySelectorAll(".nv-search-field.is-searching").forEach(function (field) {
        field.classList.remove("is-searching");
      });
    });
  });

  // SPA links: a thin bar while the next page loads; pages listed as exceptions load
  // the usual way; the new page gets ready like a loaded one.
  function isPageLoad(event) {
    return event.detail.boosted || event.detail.target === document.body;
  }

  document.addEventListener("htmx:confirm", function (event) {
    if (!event.detail.elt || !event.detail.elt.hasAttribute || !document.body.hasAttribute("hx-boost")) return;
    var exceptions = (document.body.dataset.spaExceptions || "").split(" ").filter(Boolean);
    var path = event.detail.path || "";
    var link = event.detail.elt.closest("a[href]");
    if (link && exceptions.some(function (prefix) { return path.indexOf(prefix) === 0; })) {
      event.preventDefault();
      window.location.href = link.href;
    }
  });
  document.addEventListener("htmx:beforeRequest", function (event) {
    if (isPageLoad(event)) root.setAttribute("data-navigating", "");
  });
  document.addEventListener("htmx:afterRequest", function () {
    root.removeAttribute("data-navigating");
  });
});

// Fields that offer what fits another field's value.
NavisParts.push(function options(nv) {
  "use strict";

  // Such a field says which other it waits for (`data-options-for`) and what that one held when
  // the server drew it (`data-options-given`). When the other holds something else, the form is
  // sent as it stands, without its files, and the fields that come back take the place of those
  // shown: that field, and the ones that wait for it in turn. Nothing is saved by it.

  function waiting(form) {
    return Array.prototype.slice.call(form.querySelectorAll("[data-options-for]"));
  }

  // What the form holds in the fields others wait for: an answer drawn for anything else is late.
  function held(form) {
    return waiting(form).map(function (item) {
      return item.dataset.optionsFor + "=" + nv.sentValue(form, item.dataset.optionsFor);
    }).join("&");
  }

  function later(form) {
    clearTimeout(form.optionsLater);
    form.optionsLater = setTimeout(function () { if (form.isConnected) follow(form); }, 500);
  }

  // `drawn` are the fields an answer has just brought, which aren't asked for again.
  function follow(form, drawn) {
    clearTimeout(form.optionsLater);
    var changed = waiting(form).filter(function (item) {
      if (drawn && drawn.indexOf(item) !== -1) return false;
      return nv.sentValue(form, item.dataset.optionsFor) !== item.dataset.optionsGiven;
    });
    // Changed back before the answer came: what is shown fits.
    if (!changed.length) return drop(form);
    var now = held(form);
    if (form.optionsAsked && form.optionsAsked.held === now) return;
    drop(form);
    if (nv.isHeld()) return later(form);
    ask(form, changed, now);
  }

  function drop(form) {
    if (!form.optionsAsked) return;
    form.optionsAsked.request.abort();
    form.optionsAsked = null;
    waiting(form).forEach(function (item) { delete item.dataset.optionsBusy; });
  }

  function ask(form, changed, now) {
    var asked = { held: now, request: new AbortController() };
    form.optionsAsked = asked;
    changed.forEach(function (item) {
      item.dataset.optionsBusy = "";
      delete item.dataset.optionsFailed;
    });
    var body = new FormData();
    new FormData(form).forEach(function (value, name) {
      if (typeof value === "string") body.append(name, value);
    });
    // One answer holds every field that waits for the same other. Fields that wait for others,
    // changed at the same time, are asked for once this one is in.
    nv.panelFetch(form, changed[0].dataset.optionsUrl, {
      method: "POST",
      body: body,
      signal: asked.request.signal,
    }).then(function (response) {
      if (!response.ok) throw new Error(String(response.status));
      return response.text();
    }).then(function (html) {
      if (form.optionsAsked !== asked) return;
      form.optionsAsked = null;
      if (!form.isConnected) return;
      if (held(form) !== now) return follow(form);
      follow(form, show(form, html));
    }).catch(function () {
      if (form.optionsAsked !== asked) return;
      form.optionsAsked = null;
      // The button that does the same without the script.
      changed.forEach(function (item) {
        delete item.dataset.optionsBusy;
        item.dataset.optionsFailed = "";
      });
    });
  }

  // Puts the fields of `html` in place of those shown, and returns them.
  function show(form, html) {
    var page = document.createElement("template");
    page.innerHTML = html;
    var said = [];
    var shown = [];
    Array.prototype.slice.call(page.content.querySelectorAll("[data-options-of]")).forEach(function (drawn) {
      var name = drawn.dataset.optionsOf;
      var item = waiting(form).filter(function (item) { return item.dataset.optionsOf === name; })[0];
      if (!item) return;
      var focused = item.contains(document.activeElement);
      item.replaceWith(drawn);
      shown.push(drawn);
      if (window.htmx) window.htmx.process(drawn);
      // Before the select with search is drawn over it, which takes the focus on.
      var control = focused && drawn.querySelector("select, input:not([type=hidden]), button");
      if (control) control.focus({ preventScroll: true });
      nv.setUpSelects(drawn);
      var cleared = drawn.querySelector("[data-options-cleared]");
      if (cleared) said.push(cleared.textContent.trim());
    });
    if (said.length) nv.announce(said.join(" "));
    // A field may show only while one of these holds some value.
    nv.followConditions(form);
    return shown;
  }

  // After the fields shown on a condition followed the same change (fields.js): a hidden one
  // holds nothing.
  document.addEventListener("change", function (event) {
    var form = event.target.closest && event.target.closest("form");
    if (form && form.querySelector("[data-options-for]")) follow(form);
  });

  // The session is saved whole at the end of each request: what the user sends goes first, and a
  // form still on the page after it asks again (live.js).
  document.addEventListener("navis:sending", function () {
    document.querySelectorAll("form").forEach(function (form) {
      if (!form.optionsAsked) return;
      drop(form);
      later(form);
    });
  });
});

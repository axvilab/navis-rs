// Cells edited in the table: the control in place of a value, what saves it and what puts it back.
NavisParts.push(function cells(nv) {
  "use strict";

  // A value opens on a click or by its button: a copy of its column's control (`cell_controls` in
  // values.html) takes its place, with what the record's form would start with.
  function open(cell) {
    var list = cell.closest("[data-table]");
    var control = list && list.querySelector('[data-cell-control="' + CSS.escape(cell.dataset.cellEdit) + '"]');
    if (!control || cell.querySelector("[data-cell-form]")) return;
    var id = cell.querySelector("[data-cell-focus]").id;
    var form = control.cloneNode(true);
    form.removeAttribute("data-cell-control");
    form.action = cell.dataset.url;
    form.setAttribute("hx-post", cell.dataset.url);
    var box = boxOf(form);
    var error = form.querySelector("[data-cell-error]");
    box.id = id + "-control";
    error.id = id + "-error";
    box.setAttribute("aria-describedby", error.id);
    box.value = cell.dataset.value;
    // Compared with what was there when it opened: the list may come again meanwhile.
    form.startedFrom = box.value;
    cell.appendChild(form);
    window.htmx.process(form);
    box.focus();
    if (box.matches("select")) showChoices(box);
    else box.select();
  }

  function boxOf(form) {
    return form.querySelector("input:not([type=hidden]), select");
  }

  function showChoices(select) {
    try {
      select.showPicker();
    } catch (error) {
      // Not offered here, or not after this event: the select opens as any does.
    }
  }

  function isOpen(form) {
    return !!form && form.isConnected && !form.hasAttribute("data-submitting");
  }

  function close(form, focus) {
    var button = form.parentElement.querySelector(":scope > [data-cell-focus]");
    form.remove();
    if (focus && button) button.focus({ preventScroll: true });
  }

  function save(form, stays) {
    if (!isOpen(form)) return;
    var box = boxOf(form);
    if (box.value === form.startedFrom && !box.validity.badInput) {
      close(form, stays);
    } else if (box.validity.badInput) {
      // What a number's box can't read it doesn't send either: the record would lose its value.
      wrong(form);
      form.querySelector("[data-cell-error]").textContent = box.validationMessage;
    } else if (stays || box.value !== form.refusedWith) {
      // Left again with what was refused, it stays as it is: Enter sends it once more.
      form.requestSubmit();
    }
  }

  function wrong(form) {
    var box = boxOf(form);
    if (!box) return;
    box.setAttribute("aria-invalid", "true");
    form.refusedWith = box.value;
    box.closest(".nv-control").classList.add("is-invalid");
  }

  function formOf(event) {
    return event.target.closest && event.target.closest("[data-cell-edit] > [data-cell-form]");
  }

  document.addEventListener("click", function (event) {
    var cell = event.target.closest && event.target.closest("[data-cell-edit]");
    if (!cell || formOf(event)) return;
    // A link, a copy button or a list in the value does what it does anywhere.
    var own = event.target.closest("a, button, summary, details");
    if (own && cell.contains(own) && !own.matches("[data-cell-focus]")) return;
    if (!own && String(window.getSelection()).trim()) return;
    open(cell);
  });

  document.addEventListener("keydown", function (event) {
    var form = formOf(event);
    if (!form || event.isComposing) return;
    if (event.target.matches("select")) form.byKeys = event.key !== "Enter";
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      if (isOpen(form)) close(form, true);
    } else if (event.key === "Enter" && event.target === boxOf(form)) {
      event.preventDefault();
      // After the choice a list of choices takes by the same key.
      setTimeout(function () { save(form, true); }, 0);
    }
  });

  // A choice picked in the list is the user's answer. Stepped through with the arrows, the choices
  // go by one after another: that one is saved by Enter, or by leaving the cell.
  document.addEventListener("change", function (event) {
    var form = formOf(event);
    if (form && event.target.matches("select") && !form.byKeys) save(form, true);
  });
  document.addEventListener("pointerdown", function (event) {
    var form = formOf(event);
    if (form) form.byKeys = false;
  });

  // Leaving the cell saves it; another window or tab in front of this one is not leaving.
  document.addEventListener("focusout", function (event) {
    var form = formOf(event);
    if (!form) return;
    setTimeout(function () {
      if (document.hasFocus() && !form.contains(document.activeElement)) save(form, false);
    }, 0);
  });

  // For the other files.
  nv.refreshList = refreshList;
  nv.refreshLists = refresh;

  // Saved: the list is asked for again, as other cells may have changed with this one, at the
  // address it is shown at once nothing else of it is under way, so a sort or a page opened
  // meanwhile stays.
  // Each list with what is done once it has come.
  var stale = {};
  // The lists being asked for, by what asks: the list itself, or the live block that draws it. Each
  // with the rows ticked in it, which stay so.
  var refreshing = {};

  document.addEventListener("htmx:afterRequest", function (event) {
    var form = event.detail.elt;
    if (form && form.matches && form.matches("[data-cell-form]")) {
      var list = form.closest("[data-table]");
      var status = event.detail.xhr.status;
      if (status === 422) wrong(form);
      if (status === 204 && list) {
        form.saved = true;
        turn(form);
        refreshList(list.id, saidSaved);
      }
    }
    setTimeout(refresh, 0);
  });

  // A switch shows its new state at once.
  function turn(form) {
    var button = form.querySelector("[role=switch]");
    if (!button) return;
    var on = form.elements.namedItem("value").value === "1";
    button.setAttribute("aria-checked", String(on));
    form.elements.namedItem("value").value = on ? "0" : "1";
    var error = form.parentElement.querySelector("[data-cell-error]");
    if (error) error.textContent = "";
  }

  // Asks for the list `id` again once nothing of it is under way, then calls `then` with it.
  function refreshList(id, then) {
    (stale[id] = stale[id] || []).push(then);
    setTimeout(refresh, 0);
  }

  function refresh() {
    Object.keys(stale).forEach(function (id) {
      var list = document.getElementById(id);
      if (list && (list.matches(".htmx-request") || list.querySelector(".htmx-request, .is-dragging"))) return;
      var then = stale[id];
      delete stale[id];
      if (!list || !list.dataset.here) return;
      var live = list.closest("[data-live]");
      refreshing[(live || list).id] = {
        list: id,
        then: then,
        ticked: Array.prototype.map.call(list.querySelectorAll("[data-select-row]:checked"), function (box) { return box.value; }),
      };
      if (live) window.htmx.trigger(live, "navis:live");
      else window.htmx.ajax("GET", list.dataset.here, { source: list, target: list, select: "#" + CSS.escape(id), swap: "morph:outerHTML" });
    });
  }

  // The refresh of a list that `event` is about, if it is.
  function refreshed(event) {
    var elt = event.detail.requestConfig && event.detail.requestConfig.elt;
    return (elt && refreshing[elt.id]) || null;
  }

  // The same address again is no new page to go back from.
  document.addEventListener("htmx:beforeHistoryUpdate", function (event) {
    if (refreshed(event) && event.detail.history) event.detail.history.type = "replace";
  });

  // A cell still open stays when the list comes again under it; one that was saved goes.
  if (window.Idiomorph) {
    window.Idiomorph.defaults.callbacks.beforeNodeRemoved = function (node) {
      return !(node.matches && node.matches("[data-cell-edit] > [data-cell-form]") && !node.saved);
    };
  }

  // The focus stays where the user was: on the cell saved, or the one they went on to.
  var held = null;
  document.addEventListener("htmx:beforeSwap", function () {
    var active = document.activeElement;
    var cell = active && active.closest && active.closest("td");
    var control = cell && cell.querySelector("[data-cell-focus]");
    if (!control || !(active === control || active.closest("[data-cell-form]"))) return;
    var row = cell.parentElement;
    held = {
      id: control.id,
      list: cell.closest("[data-table]").id,
      row: Array.prototype.indexOf.call(row.parentElement.children, row),
      column: cell.dataset.col,
    };
  }, true);

  document.addEventListener("htmx:afterSettle", function (event) {
    var asked = refreshed(event);
    if (asked) {
      delete refreshing[event.detail.requestConfig.elt.id];
      var list = document.getElementById(asked.list);
      if (list) settled(list, asked);
    }
    if (!held) return;
    var from = held;
    held = null;
    // A live block takes the focus of what it drew anew.
    var active = document.activeElement;
    if (active && active !== document.body && !nv.isLive(active)) return;
    var control = document.getElementById(from.id) || sameColumn(from);
    if (control) control.focus({ preventScroll: true });
  });

  function settled(list, asked) {
    asked.ticked.forEach(function (key) {
      var box = list.querySelector('[data-select-row][value="' + CSS.escape(key) + '"]');
      if (box) box.checked = true;
    });
    asked.then.forEach(function (then) { then(list); });
  }

  function saidSaved(list) {
    var said = list.querySelector("[data-cell-said]");
    if (said) said.textContent = said.dataset.saved;
  }

  // The record left the list, as one a filter no longer keeps: the row in its place.
  function sameColumn(from) {
    var list = document.getElementById(from.list);
    var rows = list ? list.querySelectorAll("tbody > tr") : [];
    var row = rows[Math.min(from.row, rows.length - 1)];
    return row && row.querySelector('[data-col="' + CSS.escape(from.column) + '"] [data-cell-focus]');
  }
});

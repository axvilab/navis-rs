// The order of a table's rows: moved by dragging a grip, or by the buttons of a row.
NavisParts.push(function rowOrder(nv) {
  "use strict";

  function rowsOf(list) {
    return Array.prototype.slice.call(list.querySelectorAll("tbody > tr[data-key]"));
  }

  document.addEventListener("pointerdown", function (event) {
    var grip = event.target.closest && event.target.closest("[data-row-grip]");
    if (!grip || event.button !== 0) return;
    var row = grip.closest("tr");
    var list = row.closest("[data-table]");
    var next = row.nextSibling;
    nv.drag(event, row, {
      rows: true,
      items: function () { return rowsOf(list); },
      end: function (moved) {
        swallowClick();
        if (moved) send(list, row, grip.dataset.rowGrip, next);
        else nv.refreshLists();
      },
    });
  });

  // Letting go ends in a click, where the row and the pointer now are: not one that opens a record.
  function swallowClick() {
    function swallow(event) {
      event.preventDefault();
      event.stopPropagation();
    }
    document.addEventListener("click", swallow, true);
    setTimeout(function () { document.removeEventListener("click", swallow, true); }, 0);
  }

  // The row says which one it now stands before; the last of the page, which it stands after.
  function send(list, row, url, next) {
    var form = document.getElementById(list.dataset.ids + "row-order");
    var rows = rowsOf(list);
    var at = rows.indexOf(row);
    var place = rows[at + 1] ? { before: rows[at + 1].dataset.key } : { after: rows[at - 1].dataset.key };
    begin(form, list, row, null).back = function () { row.parentElement.insertBefore(row, next); };
    window.htmx.ajax("POST", url, { source: form, values: place, swap: "none" });
  }

  // What is being moved, until the list comes again.
  function begin(form, list, row, way) {
    form.moving = {
      list: list.id,
      key: row.dataset.key,
      title: row.querySelector("[data-row-title]").dataset.rowTitle,
      way: way,
      at: rowsOf(list).indexOf(row),
    };
    return form.moving;
  }

  // A button of a row sends the form itself.
  document.addEventListener("submit", function (event) {
    var button = event.submitter;
    if (!event.target.matches("[data-row-order]") || !button) return;
    begin(event.target, button.closest("[data-table]"), button.closest("tr"), button.value);
  }, true);

  // The list is asked for again whatever the answer: others may have moved its rows too.
  document.addEventListener("htmx:afterRequest", function (event) {
    var form = event.detail.elt;
    var moving = form && form.moving;
    if (!moving) return;
    form.moving = null;
    if (!event.detail.successful && moving.back) moving.back();
    nv.refreshList(moving.list, function (list) { settled(list, moving, event.detail.successful); });
  });

  // Says where the row is now, and leaves the focus on the button that moved it, or beside it.
  function settled(list, moving, done) {
    var rows = rowsOf(list);
    var at = rows.findIndex(function (row) { return row.dataset.key === moving.key; });
    var said = list.querySelector("[data-row-said]");
    if (said && done) {
      var first = Number(said.dataset.first);
      said.textContent = at < 0
        ? said.dataset.away.replace("{title}", function () { return moving.title; })
        : moving.title + ": " + (first + at) + " / " + (said.dataset.total || first + rows.length - 1);
    }
    var active = document.activeElement;
    if (!moving.way || (active && active !== document.body)) return;
    var row = rows[at < 0 ? Math.min(moving.at, rows.length - 1) : at];
    var button = row && (row.querySelector('[data-row-move="' + moving.way + '"]:enabled') || row.querySelector("[data-row-move]:enabled"));
    if (button) button.focus({ preventScroll: at < 0 });
  }
});

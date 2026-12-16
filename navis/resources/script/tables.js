// Tables: the column manager, rows, rows selected for bulk actions, the width of the cells.
NavisParts.push(function tables(nv) {
  "use strict";

  // For the other files.
  nv.applyAllColumns = applyAllColumns;
  nv.watchCuts = watchCuts;

  // Table columns: users hide, show and (when the table allows it) move them in the
  // column manager. The server keeps the choice for this browser and draws the table by
  // it; the manager starts from it as
  // { visible: { name: bool }, order: [key], groups: { key: [key] } }.
  function columnChoices(manager) {
    var stored;
    try {
      stored = JSON.parse(manager.dataset.choices || "{}");
    } catch (error) {
      stored = {};
    }
    stored.visible = stored.visible || {};
    stored.order = stored.order || [];
    stored.groups = stored.groups || {};
    return stored;
  }

  // An attribute set or taken away only when it changes, so a table already right isn't
  // restyled.
  function setFlag(element, name, on) {
    if (element.hasAttribute(name) !== on) element.toggleAttribute(name, on);
  }

  // A group's label spans the columns of the group that are shown right now: some
  // may be turned off by the user or hidden on narrow screens. Measuring only reads, so
  // the spans of every table are measured first and set after.
  function groupSpans(list) {
    var cells = list.querySelectorAll("[data-members]");
    if (!cells.length) return [];
    var headers = {};
    list.querySelectorAll("thead th[data-col]").forEach(function (header) { headers[header.dataset.col] = header; });
    return Array.prototype.map.call(cells, function (cell) {
      var shown = cell.dataset.members.split(" ").filter(function (name) {
        return headers[name] && getComputedStyle(headers[name]).display !== "none";
      }).length;
      return { cell: cell, shown: shown };
    });
  }

  function setGroupSpans(spans) {
    spans.forEach(function (span) {
      var wide = Math.max(span.shown, 1);
      if (span.cell.colSpan !== wide) span.cell.colSpan = wide;
      setFlag(span.cell, "data-empty", span.shown === 0);
    });
  }

  function layoutGroups(lists) {
    lists.map(groupSpans).forEach(setGroupSpans);
  }

  // Columns hidden on narrow screens come and go with the window's width: the spans follow,
  // once a frame however often the window reports.
  var resizeFrame = 0;
  window.addEventListener("resize", function () {
    if (resizeFrame) return;
    resizeFrame = requestAnimationFrame(function () {
      resizeFrame = 0;
      layoutGroups(Array.prototype.slice.call(document.querySelectorAll("[data-table]")));
    });
  });

  // Sends the choice to keep; an empty one forgets it. The table is already shown by it.
  function saveColumnChoices(manager, choices) {
    var kept = choices ? JSON.stringify(choices) : "";
    manager.dataset.choices = kept || "{}";
    var body = new URLSearchParams();
    body.set("_token", document.body.dataset.csrf || "");
    if (kept) body.set("choices", kept);
    nv.panelFetch(manager, manager.dataset.save, {
      method: "POST",
      body: body,
      headers: { "X-Requested-With": "XMLHttpRequest" },
    }).catch(function () {});
  }

  function childItems(container) {
    return Array.prototype.filter.call(container.children, function (child) {
      return child.hasAttribute("data-manager-item");
    });
  }

  // The manager's lists put in a stored order; entries it does not know stay last.
  function orderManager(manager, choices) {
    var arrange = function (container, keys) {
      var items = childItems(container);
      var rank = function (item) {
        var at = keys.indexOf(item.dataset.managerItem);
        return at === -1 ? keys.length + Number(item.dataset.index) : at;
      };
      var sorted = items.slice().sort(function (a, b) { return rank(a) - rank(b); });
      // Entries already in order stay where they are: moving one takes the focus out of it.
      if (sorted.every(function (item, at) { return item === items[at]; })) return;
      sorted.forEach(function (item) { container.appendChild(item); });
    };
    var top = manager.querySelector(".nv-columns-list");
    arrange(top, choices.order);
    top.querySelectorAll(".nv-columns-group").forEach(function (group) {
      arrange(group.querySelector(".nv-columns-children"), choices.groups[group.dataset.managerItem] || []);
    });
  }

  // What the manager shows now, as choices to keep.
  function managerChoices(manager) {
    var choices = { visible: {}, order: [], groups: {} };
    manager.querySelectorAll("[data-column-toggle]").forEach(function (box) {
      choices.visible[box.dataset.columnToggle] = box.checked;
    });
    var top = manager.querySelector(".nv-columns-list");
    childItems(top).forEach(function (item) {
      choices.order.push(item.dataset.managerItem);
      var children = item.querySelector(".nv-columns-children");
      if (children) {
        choices.groups[item.dataset.managerItem] = childItems(children).map(function (child) {
          return child.dataset.managerItem;
        });
      }
    });
    return choices;
  }

  // A group's checkbox: on when all its columns are, half when some are.
  function syncGroupBoxes(manager) {
    manager.querySelectorAll("[data-column-group]").forEach(function (box) {
      var group = box.closest(".nv-columns-group");
      // Fixed columns count as shown: a group with one is never wholly off.
      var members = group.querySelectorAll("[data-column-toggle], [data-column-fixed]");
      var on = Array.prototype.filter.call(members, function (member) { return member.checked; }).length;
      box.checked = on > 0;
      box.indeterminate = on > 0 && on < members.length;
    });
  }

  // The move buttons of an entry are off at the ends of its list.
  function syncMoveButtons(manager) {
    manager.querySelectorAll("[data-manager-item]").forEach(function (item) {
      var siblings = childItems(item.parentElement);
      var at = siblings.indexOf(item);
      var own = item.querySelector(".nv-columns-move");
      if (!own || own.closest("[data-manager-item]") !== item) return;
      own.querySelector('[data-column-move="up"]').disabled = at === 0;
      own.querySelector('[data-column-move="down"]').disabled = at === siblings.length - 1;
    });
  }

  // The table's cells put in the manager's order: every row's cells by column, and the
  // group row's labels by group.
  function orderTable(list, manager) {
    var names = [];
    var top = manager.querySelector(".nv-columns-list");
    childItems(top).forEach(function (item) {
      var children = item.querySelector(".nv-columns-children");
      (children ? childItems(children) : [item]).forEach(function (column) {
        names.push(column.dataset.managerItem.slice(2));
      });
    });
    if (!names.length) return;
    var place = function (name) {
      var at = names.indexOf(name);
      return at === -1 ? names.length : at;
    };
    list.querySelectorAll("table tr").forEach(function (row) {
      if (row.classList.contains("nv-group-row")) return;
      var cells = Array.prototype.filter.call(row.children, function (cell) { return cell.dataset.col; });
      if (cells.length < 2) return;
      var sorted = cells
        .map(function (cell, at) { return { cell: cell, rank: place(cell.dataset.col) * 1000 + at }; })
        .sort(function (a, b) { return a.rank - b.rank; });
      // A row already in order, as the server draws it, is left alone.
      if (sorted.every(function (entry, at) { return entry.cell === cells[at]; })) return;
      sorted.forEach(function (entry) { row.appendChild(entry.cell); });
      // Cells after the columns, such as the row's actions, stay last.
      row.querySelectorAll(":scope > [data-trailing]").forEach(function (cell) { row.appendChild(cell); });
    });
    var groupRow = list.querySelector(".nv-group-row");
    if (groupRow) {
      // One cell per group, and one per column outside a group, in the new order.
      var groups = {};
      groupRow.querySelectorAll("[data-group]").forEach(function (cell) { groups[cell.dataset.group] = cell; });
      var now = Array.prototype.filter.call(groupRow.children, function (cell) { return cell.hasAttribute("data-members"); })
        .map(function (cell) { return cell.dataset.group ? "g " + cell.dataset.group : "m " + cell.dataset.members; });
      var wanted = childItems(top).map(function (item) {
        var key = item.dataset.managerItem;
        return groups[key] ? "g " + key : "m " + key.slice(2);
      });
      if (now.join("|") === wanted.join("|")) return;
      groupRow.querySelectorAll("td[data-members]").forEach(function (cell) { cell.remove(); });
      childItems(top).forEach(function (item) {
        var key = item.dataset.managerItem;
        if (groups[key]) {
          groupRow.appendChild(groups[key]);
          delete groups[key];
        } else {
          var blank = document.createElement("td");
          blank.dataset.members = key.slice(2);
          groupRow.appendChild(blank);
        }
      });
      // Groups the manager doesn't move, such as a related list's own columns, stay last.
      Object.keys(groups).forEach(function (key) { groupRow.appendChild(groups[key]); });
      groupRow.querySelectorAll(":scope > [data-trailing]").forEach(function (cell) { groupRow.appendChild(cell); });
    }
  }

  function applyColumns(list) {
    var manager = list.querySelector("[data-column-manager]");
    if (!manager) return;
    var choices = columnChoices(manager);
    list.querySelectorAll("[data-column-toggle]").forEach(function (box) {
      var name = box.dataset.columnToggle;
      if (name in choices.visible) box.checked = choices.visible[name];
      // Attributes, not inline styles, so a column hidden on small screens stays
      // hidden there even after the user turned it on.
      list.querySelectorAll('[data-col="' + name + '"]').forEach(function (cell) {
        setFlag(cell, "data-user-hidden", !box.checked);
        setFlag(cell, "data-shown", box.checked);
      });
    });
    orderManager(manager, choices);
    if (manager.hasAttribute("data-reorderable")) orderTable(list, manager);
    syncGroupBoxes(manager);
    syncMoveButtons(manager);
  }

  // The tables' columns as chosen, then their groups' spans: every change first, then one
  // measuring of them all, so the browser works out the styles once.
  function layoutTables(lists) {
    lists.forEach(applyColumns);
    layoutGroups(lists);
  }

  // A change in the manager: shown at once and kept.
  function managerChanged(manager) {
    var choices = managerChoices(manager);
    saveColumnChoices(manager, choices);
    layoutTables([manager.closest("[data-table]")]);
  }

  document.addEventListener("change", function (event) {
    var manager = event.target.closest && event.target.closest("[data-column-manager]");
    if (!manager) return;
    var group = event.target.closest("[data-column-group]");
    if (group) {
      var members = group.closest(".nv-columns-group").querySelectorAll("[data-column-toggle]");
      // A half-on group turns all on; otherwise it follows its own box.
      var on = group.dataset.wasIndeterminate === "true" ? true : group.checked;
      members.forEach(function (member) { member.checked = on; });
    }
    if (event.target.closest("[data-column-toggle]") || group) managerChanged(manager);
  });

  // The group box's state before the click, which the click itself clears.
  document.addEventListener("pointerdown", function (event) {
    var group = event.target.closest && event.target.closest(".nv-columns-item.is-group");
    var box = group && group.querySelector("[data-column-group]");
    if (box) box.dataset.wasIndeterminate = String(box.indeterminate);
  }, true);
  document.addEventListener("keydown", function (event) {
    var box = event.target.closest && event.target.closest("[data-column-group]");
    if (box) box.dataset.wasIndeterminate = String(box.indeterminate);
  }, true);

  document.addEventListener("click", function (event) {
    var move = event.target.closest && event.target.closest("[data-column-move]");
    if (move) {
      // Without the script the button sends the manager's form; here the move shows at once.
      event.preventDefault();
      var item = move.closest("[data-manager-item]");
      var manager = item.closest("[data-column-manager]");
      var siblings = childItems(item.parentElement);
      var at = siblings.indexOf(item);
      if (move.dataset.columnMove === "up" && at > 0) item.parentElement.insertBefore(item, siblings[at - 1]);
      if (move.dataset.columnMove === "down" && at < siblings.length - 1) item.parentElement.insertBefore(siblings[at + 1], item);
      managerChanged(manager);
      // The button may now be off: keep the focus on the entry's other button.
      var buttons = item.querySelectorAll(".nv-columns-move-button");
      if (move.disabled) {
        var other = Array.prototype.find.call(buttons, function (button) { return !button.disabled; });
        if (other) other.focus();
      } else {
        move.focus();
      }
      announceMove(manager, item);
      return;
    }
    var reset = event.target.closest && event.target.closest("[data-columns-reset]");
    if (!reset) return;
    event.preventDefault();
    var resetManager = reset.closest("[data-column-manager]");
    resetManager.querySelectorAll("[data-column-toggle]").forEach(function (box) {
      box.checked = box.dataset.default === "true";
    });
    // Back in the table's own order.
    orderManager(resetManager, { order: [], groups: {} });
    saveColumnChoices(resetManager, null);
    layoutTables([resetManager.closest("[data-table]")]);
  });

  // A click on a row, outside its links, buttons and boxes, does what the row's link does:
  // opens its form, or goes where the table sends it. Selecting text is not a click, and a
  // click with Ctrl or Cmd opens a new tab.
  document.addEventListener("click", function (event) {
    var row = event.target.closest && event.target.closest("tr[data-row-click]");
    if (!row || event.button !== 0) return;
    if (event.target.closest("a, button, input, label, select, textarea, summary, [data-refused], [data-dropdown-panel], [data-tooltip-trigger], [data-cell-edit], .nv-cell-switch")) return;
    if (String(window.getSelection && window.getSelection()).trim()) return;
    var link = row.querySelector("[data-row-link]");
    if (!link) return;
    if (event.ctrlKey || event.metaKey) {
      window.open(link.href, "_blank", "noopener");
      return;
    }
    link.click();
  });

  // A filter's answer may arrive while the user goes on typing in another of its boxes: the
  // morph keeps what they typed, and this sends it, as the swap dropped the waiting request.
  document.addEventListener("htmx:afterSettle", function () {
    var field = document.activeElement;
    if (!field || !field.closest || !field.closest(".nv-filter-form")) return;
    if ("defaultValue" in field && field.value !== field.defaultValue) {
      field.dispatchEvent(new Event("input", { bubbles: true }));
    }
  });

  // Tells screen readers where an entry of the manager now is.
  function announceMove(manager, item) {
    var label = item.querySelector(".nv-choice-label, .nv-columns-group-label");
    var said = manager.querySelector("[data-columns-announce]");
    if (!said || !label) return;
    var siblings = childItems(item.parentElement);
    said.textContent = (manager.dataset.movedText || "{column}: {position} / {count}")
      .replace("{column}", label.textContent.trim())
      .replace("{position}", siblings.indexOf(item) + 1)
      .replace("{count}", siblings.length);
  }

  // Entries move by dragging their grip, each within its own list: groups among groups,
  // columns within their group. Pointer events, so a mouse, a pen and a finger work alike;
  // the others slide out of the way.
  document.addEventListener("pointerdown", function (event) {
    var grip = event.target.closest && event.target.closest(".nv-columns-drag");
    if (!grip || event.button !== 0) return;
    var item = grip.closest("[data-manager-item]");
    var list = item.parentElement;
    var manager = item.closest("[data-column-manager]");
    var from = childItems(list).indexOf(item);
    event.preventDefault();
    item.classList.add("is-dragging");

    // The other entry of this list under the pointer, by where the entries are laid out
    // rather than where they are seen: the ones sliding aside are still on their way.
    var entryAt = function (x, y) {
      var frame = item.offsetParent;
      var origin = frame.getBoundingClientRect();
      var left = x - origin.left - frame.clientLeft + frame.scrollLeft;
      var top = y - origin.top - frame.clientTop + frame.scrollTop;
      return childItems(list).find(function (entry) {
        return entry !== item
          && left >= entry.offsetLeft && left < entry.offsetLeft + entry.offsetWidth
          && top >= entry.offsetTop && top < entry.offsetTop + entry.offsetHeight;
      }) || null;
    };
    var slide = function (change) {
      var siblings = childItems(list);
      var before = siblings.map(function (sibling) { return sibling.getBoundingClientRect(); });
      change();
      siblings.forEach(function (sibling, at) {
        var now = sibling.getBoundingClientRect();
        var dx = before[at].left - now.left;
        var dy = before[at].top - now.top;
        if (!dx && !dy) return;
        sibling.animate([{ transform: "translate(" + dx + "px, " + dy + "px)" }, { transform: "none" }], {
          duration: 150,
          easing: "ease-out",
        });
      });
    };
    var move = function (moved) {
      var target = entryAt(moved.clientX, moved.clientY);
      if (!target) return;
      var siblings = childItems(list);
      var forward = siblings.indexOf(target) > siblings.indexOf(item);
      slide(function () { list.insertBefore(item, forward ? target.nextSibling : target); });
    };
    var end = function (ended) {
      // A quick hand may let go before the last move arrives.
      if (ended.type === "pointerup") move(ended);
      document.removeEventListener("pointermove", move);
      document.removeEventListener("pointerup", end);
      document.removeEventListener("pointercancel", end);
      item.classList.remove("is-dragging");
      if (childItems(list).indexOf(item) === from) return;
      managerChanged(manager);
      announceMove(manager, item);
    };
    // On the document: moving the entry in the page ends a pointer capture on its grip.
    document.addEventListener("pointermove", move);
    document.addEventListener("pointerup", end);
    document.addEventListener("pointercancel", end);
  });

  function applyAllColumns() {
    layoutTables(Array.prototype.slice.call(document.querySelectorAll("[data-table]")));
  }

  // A swap lays out only the tables it touched: the one it is in, or those it brought. A
  // dialog or a menu leaves the tables alone, and a new page is laid out when it is ready.
  // Swaps settling together are laid out once, before the next frame is drawn.
  var settledTables = [];
  document.addEventListener("htmx:afterSettle", function (event) {
    var element = event.detail.elt;
    if (!element || !element.querySelectorAll || nv.isPageSwap(event)) return;
    var own = element.closest("[data-table]");
    var touched = own ? [own] : Array.prototype.slice.call(element.querySelectorAll("[data-table]"));
    if (!touched.length) return;
    var waiting = settledTables.length > 0;
    touched.forEach(function (list) {
      if (settledTables.indexOf(list) === -1) settledTables.push(list);
    });
    if (waiting) return;
    requestAnimationFrame(function () {
      var lists = settledTables.filter(function (list) { return list.isConnected; });
      settledTables = [];
      layoutTables(lists);
    });
  });

  // Selecting rows for bulk actions: the bar shows while any row is checked and says
  // how many; the header's box checks or clears the page. "All 340 matching" stands for every
  // record of the list, this page's among them: checking it checks the page, and a row taken
  // off takes it off.
  function selectedCount(list) {
    var all = list.querySelector("[data-all-matching]:checked");
    return all ? Number(all.value) : list.querySelectorAll("[data-select-row]:checked").length;
  }
  nv.selectedCount = selectedCount;
  function syncBulk(list) {
    var bar = list && list.querySelector("[data-bulk]");
    if (!bar) return;
    var rows = list.querySelectorAll("[data-select-row]");
    var checked = list.querySelectorAll("[data-select-row]:checked").length;
    // At the table's limit, the other rows cannot be added.
    var max = Number(bar.dataset.maxSelectable) || Infinity;
    rows.forEach(function (box) { box.disabled = !box.checked && checked >= max; });
    bar.hidden = checked === 0;
    var matching = bar.querySelector("[data-all-matching]");
    if (matching && checked < rows.length) matching.checked = false;
    var count = bar.querySelector("[data-bulk-count]");
    if (count) count.textContent = nv.countForm(count.dataset.forms, selectedCount(list));
    var all = list.querySelector("[data-select-all]");
    if (all) {
      all.checked = checked > 0 && checked === rows.length;
      all.indeterminate = checked > 0 && checked < rows.length;
    }
  }
  document.addEventListener("change", function (event) {
    var target = event.target;
    if (!target.matches || !target.matches("[data-select-row], [data-select-all], [data-all-matching]")) return;
    var list = target.closest(".nv-list");
    if (target.matches("[data-all-matching]")) {
      if (target.checked) list.querySelectorAll("[data-select-row]").forEach(function (box) { box.checked = true; });
    } else if (target.matches("[data-select-all]")) {
      var bar = list.querySelector("[data-bulk]");
      var room = Number(bar && bar.dataset.maxSelectable) || Infinity;
      list.querySelectorAll("[data-select-row]").forEach(function (box) {
        if (!target.checked) box.checked = false;
        else if (room > 0 && !box.checked) { box.checked = true; room -= 1; }
        else if (box.checked) room -= 1;
      });
    }
    syncBulk(list);
  });
  function syncAllBulk(scope) {
    (scope || document).querySelectorAll(".nv-list").forEach(syncBulk);
  }
  // Another state of the list matches other records: nobody chose all of those yet.
  document.addEventListener("htmx:beforeSwap", function (event) {
    var target = event.detail.target;
    if (!target || !target.matches || !target.matches(".nv-list, body")) return;
    target.querySelectorAll("[data-all-matching]").forEach(function (box) { box.checked = false; });
  });
  document.addEventListener("htmx:afterSettle", function () { syncAllBulk(document); });
  syncAllBulk(document);

  // The trailing column's shade shows only while columns go on under it, that is while the
  // table is cut at its end: kept up to date as the table scrolls, as the window or the table
  // changes size (a column hidden or shown), and after a swap.
  function markCut(scroll) {
    var rest = scroll.scrollWidth - scroll.clientWidth - Math.abs(scroll.scrollLeft);
    scroll.classList.toggle("is-cut-end", rest > 1);
  }
  var cutWatcher = window.ResizeObserver ? new ResizeObserver(function (entries) {
    entries.forEach(function (entry) {
      var scroll = entry.target.closest(".nv-table-scroll");
      if (scroll) markCut(scroll);
    });
  }) : null;
  // A long text ends in an ellipsis at a width set by the window, so it doesn't push the other
  // columns out of sight. While the whole table fits, that cap goes: the text shows whole and
  // the room to spare is the text's, not a gap. When it fits only with a cap, the record's
  // title (the first text column) keeps its whole width and the other texts get the widest cap
  // that still fits; when even the least cap doesn't, the title is capped too, at the widest
  // that fits; when nothing fits, the table scrolls, its title capped at a generous width.
  // A phone's cards keep their own.
  var phone = window.matchMedia("(max-width: 39.99rem)");
  function fits(scroll) {
    return scroll.scrollWidth <= scroll.clientWidth + 1;
  }
  function titleCells(table) {
    var heads = table.querySelectorAll("thead th[data-col]:not([data-shrink])");
    for (var i = 0; i < heads.length; i++) {
      if (getComputedStyle(heads[i]).display === "none") continue;
      var name = heads[i].getAttribute("data-col");
      return table.querySelectorAll('[data-col="' + CSS.escape(name) + '"]');
    }
    return [];
  }
  function capTitle(cells, cap) {
    cells.forEach(function (cell) {
      if (cap) cell.style.setProperty("--nv-cell-cap", cap);
      else cell.style.removeProperty("--nv-cell-cap");
    });
  }
  function fitText(scroll) {
    var table = scroll.querySelector(".nv-table");
    if (!table) return;
    var title = titleCells(table);
    table.style.removeProperty("--nv-cell-cap");
    capTitle(title, null);
    if (phone.matches) return;
    table.style.setProperty("--nv-cell-cap", "none");
    if (fits(scroll)) return;
    capTitle(title, "none");
    var least = parseFloat(getComputedStyle(document.documentElement).fontSize) * 6;
    table.style.setProperty("--nv-cell-cap", least + "px");
    if (!fits(scroll)) {
      // The title gives up room too, as little as it must, before columns go under the row
      // actions.
      capTitle(title, least + "px");
      if (!fits(scroll)) {
        table.style.removeProperty("--nv-cell-cap");
        capTitle(title, "22rem");
        return;
      }
      var low = least;
      var high = scroll.clientWidth;
      for (var turn = 0; turn < 8; turn++) {
        var cap = (low + high) / 2;
        capTitle(title, cap + "px");
        if (fits(scroll)) low = cap;
        else high = cap;
      }
      capTitle(title, Math.floor(low) + "px");
      return;
    }
    var most = scroll.clientWidth;
    for (var step = 0; step < 8; step++) {
      var middle = (least + most) / 2;
      table.style.setProperty("--nv-cell-cap", middle + "px");
      if (fits(scroll)) least = middle;
      else most = middle;
    }
    table.style.setProperty("--nv-cell-cap", Math.floor(least) + "px");
  }
  // An opened list keeps to its column's width and wraps, so the other columns stay put.
  document.addEventListener("click", function (event) {
    var summary = event.target.closest && event.target.closest(".nv-table .nv-cell-many > summary");
    if (!summary) return;
    var many = summary.parentElement;
    if (many.open) {
      many.style.removeProperty("max-width");
      return;
    }
    var main = many.parentElement;
    many.style.maxWidth = Math.max(main.getBoundingClientRect().width, 96) + "px";
  });
  function watchCuts() {
    document.querySelectorAll(".nv-table-scroll").forEach(function (scroll) {
      fitText(scroll);
      markCut(scroll);
      if (!cutWatcher) return;
      [scroll, scroll.querySelector(".nv-table")].forEach(function (each) {
        if (!each || each.cutWatched) return;
        each.cutWatched = true;
        cutWatcher.observe(each);
      });
    });
  }
  document.addEventListener("scroll", function (event) {
    var scroll = event.target;
    if (scroll.classList && scroll.classList.contains("nv-table-scroll")) markCut(scroll);
  }, true);
});

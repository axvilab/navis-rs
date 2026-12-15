// Navis: small behaviours on top of server-rendered pages. Everything works
// without this file; it only makes the panel nicer to use.

// Loaded in the head without defer, so this part runs before the first paint: the page
// never flashes a theme or sidebar other than the one the user chose. The server draws the
// page in the theme and density the user picked; only "as the system says" needs the browser.
(function () {
  "use strict";

  var root = document.documentElement;
  // Styles that only make sense with this file running, such as the column manager's grip.
  root.setAttribute("data-script", "");
  if (root.dataset.userTheme === "system" && matchMedia("(prefers-color-scheme: dark)").matches) root.dataset.theme = "dark";
  // The sidebar as the user left it, when the panel lets them fold it.
  var sidebar = localStorage.getItem("nv-sidebar");
  if (sidebar === "collapsed" && root.dataset.sidebarMode === "rail") root.dataset.sidebar = "collapsed";
  if (sidebar === "collapsed" && root.dataset.sidebarMode === "hidden") root.dataset.sidebar = "hidden";
})();

// The rest waits for the page, and for htmx and idiomorph, which load deferred.
document.addEventListener("DOMContentLoaded", function () {
  "use strict";

  var root = document.documentElement;

  // A request of the script's own that needs the user signed in. It says what HTMX says of its
  // requests: that it comes from a script, the page it was sent from, and, inside a dialog or a
  // drawer, the page of its own that what the dialog shows has. After the session ended the
  // panel answers it as it answers HTMX, with `HX-Redirect` to the sign-in page, and the whole
  // page goes there; the promise then never settles, so the caller shows no failure meanwhile.
  function panelFetch(from, url, options) {
    var headers = { "HX-Request": "true", "HX-Current-URL": location.href };
    var dialog = from && from.closest("dialog[hx-headers]");
    if (dialog) {
      try {
        var page = JSON.parse(dialog.getAttribute("hx-headers"))["Navis-Page"];
        if (page) headers["Navis-Page"] = page;
      } catch (error) {}
    }
    options.credentials = "same-origin";
    options.headers = Object.assign(headers, options.headers);
    return fetch(url, options).then(function (response) {
      var signIn = response.headers.get("HX-Redirect");
      if (!signIn) return response;
      location.href = signIn;
      return new Promise(function () {});
    });
  }

  // Theme: light, dark or following the system; density: compact, comfortable or spacious.
  // Each is a form of the user menu the server answers with a cookie; here a pick shows at
  // once and the form is sent in the background.
  var prefersDark = matchMedia("(prefers-color-scheme: dark)");

  function applyTheme() {
    var theme = root.dataset.userTheme || "system";
    var dark = theme === "dark" || (theme === "system" && prefersDark.matches);
    root.dataset.theme = dark ? "dark" : "light";
    document.querySelectorAll("[data-theme-choice]").forEach(function (button) {
      button.setAttribute("aria-checked", String(button.dataset.themeChoice === theme));
    });
  }

  prefersDark.addEventListener("change", applyTheme);

  function showDensity() {
    document.querySelectorAll("[data-density-choice]").forEach(function (button) {
      button.setAttribute("aria-checked", String(button.dataset.densityChoice === root.dataset.density));
    });
  }

  function pickLook(button) {
    if (button.hasAttribute("data-theme-choice")) {
      root.dataset.userTheme = button.dataset.themeChoice;
      applyTheme();
    } else {
      root.dataset.density = button.dataset.densityChoice;
      showDensity();
    }
    var body = new URLSearchParams(new FormData(button.form));
    body.set(button.name, button.value);
    fetch(button.form.action, {
      method: "POST",
      body: body,
      credentials: "same-origin",
      headers: { "X-Requested-With": "XMLHttpRequest" },
    }).catch(function () {});
  }

  // Sidebar: on wide screens its button folds it to a rail of icons or hides it, as
  // the panel says (remembered); on narrow screens it slides in over the page.
  var narrow = matchMedia("(max-width: 52rem)");

  // The button that opened the drawer, to give the focus back to.
  var drawerOpener = null;

  // What the sidebar's buttons and screen readers see: whether it is open, and, on
  // narrow screens, a closed drawer out of reach of the keyboard as well as the eye.
  function syncSidebar() {
    var sidebar = document.getElementById("nv-sidebar");
    var open = narrow.matches
      ? root.hasAttribute("data-sidebar-open")
      : root.dataset.sidebar !== "collapsed" && root.dataset.sidebar !== "hidden";
    if (sidebar) sidebar.inert = narrow.matches && !open;
    document.querySelectorAll("[data-sidebar-toggle]").forEach(function (toggle) {
      toggle.setAttribute("aria-expanded", String(open));
    });
  }

  function visible(element) {
    return element && element.getClientRects().length > 0 && !element.closest("[inert]");
  }

  function openDrawer(open, opener) {
    var scrim = document.querySelector(".nv-scrim");
    var main = document.querySelector(".nv-main");
    var wasOpen = root.hasAttribute("data-sidebar-open");
    if (open) root.setAttribute("data-sidebar-open", "");
    else root.removeAttribute("data-sidebar-open");
    if (scrim) scrim.hidden = !open;
    // While the drawer is open the page behind it cannot be reached.
    if (main) main.inert = open;
    syncSidebar();
    if (open) {
      drawerOpener = opener || document.activeElement;
      var first = document.querySelector("#nv-sidebar a, #nv-sidebar button");
      if (first) first.focus();
    } else if (wasOpen) {
      // Back to the button that opened it, or else the first toggle that can be seen.
      var back = visible(drawerOpener)
        ? drawerOpener
        : Array.prototype.find.call(document.querySelectorAll("[data-sidebar-toggle]"), visible);
      if (back) back.focus();
      drawerOpener = null;
    }
  }

  function toggleSidebar(opener) {
    if (narrow.matches) {
      openDrawer(!root.hasAttribute("data-sidebar-open"), opener);
      return;
    }
    var mode = root.dataset.sidebarMode;
    if (mode === "fixed") return;
    var folded = mode === "hidden" ? "hidden" : "collapsed";
    var isFolded = root.dataset.sidebar === folded;
    if (isFolded) delete root.dataset.sidebar;
    else root.dataset.sidebar = folded;
    localStorage.setItem("nv-sidebar", isFolded ? "expanded" : "collapsed");
    hideTooltip();
    syncSidebar();
  }

  document.addEventListener("keydown", function (event) {
    if (event.key === "Escape" && root.hasAttribute("data-sidebar-open")) openDrawer(false);
  });
  // A drawer opened on a narrow window closes once the window is wide: the sidebar is
  // back in the page then. The resize check covers browsers that skip the change
  // event when the window goes wide and narrow again quickly.
  narrow.addEventListener("change", function () {
    openDrawer(false);
    syncSidebar();
  });
  window.addEventListener("resize", function () {
    if (!narrow.matches && root.hasAttribute("data-sidebar-open")) openDrawer(false);
  });

  // Tooltips: the rail's labels beside its items, and any `data-tooltip` above its
  // element; on hover and keyboard focus.
  var tooltip = null;

  function tooltipFor(target) {
    if (!target || !target.closest) return null;
    var item = target.closest("#nv-sidebar [data-label]");
    if (item && !narrow.matches && root.dataset.sidebar === "collapsed") {
      return { element: item, text: item.dataset.label, beside: true };
    }
    // A copy button that just copied says so, whatever its usual tooltip.
    var tipped = target.closest("[data-tooltip], [data-copy-feedback]");
    return tipped ? { element: tipped, text: tipped.dataset.copyFeedback || tipped.dataset.tooltip, beside: false } : null;
  }

  function showTooltip(found) {
    if (!found || !found.text) return;
    if (!tooltip) {
      tooltip = document.createElement("div");
      tooltip.className = "nv-tooltip";
      // Screen readers get the text from the element itself (see describeTooltips);
      // this floating copy is for the eye.
      tooltip.setAttribute("aria-hidden", "true");
    }
    // Inside an open dialog it shows in the dialog's own layer, over its dimmed backdrop.
    var host = found.element.closest("dialog[open]") || document.body;
    if (tooltip.parentNode !== host) host.appendChild(tooltip);
    tooltip.textContent = found.text;
    // Measured at the window's start, so the room left of its last place doesn't wrap it.
    tooltip.style.left = "0px";
    tooltip.style.top = "0px";
    tooltip.hidden = false;
    var box = found.element.getBoundingClientRect();
    var rtl = getComputedStyle(found.element).direction === "rtl";
    if (found.beside) {
      tooltip.style.top = box.top + box.height / 2 - tooltip.offsetHeight / 2 + "px";
      tooltip.style.left = rtl ? box.left - tooltip.offsetWidth - 8 + "px" : box.right + 8 + "px";
      return;
    }
    // Above the element, centred, kept inside the window; below when there is no room.
    var left = box.left + box.width / 2 - tooltip.offsetWidth / 2;
    left = Math.max(8, Math.min(left, window.innerWidth - tooltip.offsetWidth - 8));
    var top = box.top - tooltip.offsetHeight - 8;
    if (top < 8) top = box.bottom + 8;
    tooltip.style.left = left + "px";
    tooltip.style.top = top + "px";
  }

  function hideTooltip() {
    if (tooltip) tooltip.hidden = true;
  }

  ["mouseover", "focusin"].forEach(function (type) {
    document.addEventListener(type, function (event) {
      var found = tooltipFor(event.target);
      if (found && !(dropdownOf(found.element) && dropdownOf(found.element).classList.contains("is-open"))) showTooltip(found);
    });
  });
  ["mouseout", "focusout"].forEach(function (type) {
    document.addEventListener(type, function (event) {
      if (tooltipFor(event.target)) hideTooltip();
    });
  });
  window.addEventListener("scroll", hideTooltip, { passive: true, capture: true });
  // Escape hides a tooltip, as WAI-ARIA asks, and nothing else.
  document.addEventListener("keydown", function (event) {
    if (event.key === "Escape" && tooltip && !tooltip.hidden) hideTooltip();
  });

  // What a tooltip says, for screen readers too: the element is described by a
  // hidden copy of the text inside it (hidden text is left out of its name, so a
  // column keeps its name). A tooltip that repeats what the element already says
  // adds nothing and is left alone.
  var tooltipCount = 0;
  function describeTooltips(scope) {
    (scope || document).querySelectorAll("[data-tooltip]:not([data-tooltip-read])").forEach(function (element) {
      element.setAttribute("data-tooltip-read", "");
      var text = element.dataset.tooltip;
      var said = ((element.getAttribute("aria-label") || "") + " " + element.textContent).trim();
      if (!text || said.indexOf(text) !== -1 || element.matches("input, select, textarea, img")) return;
      var copy = document.createElement("span");
      copy.hidden = true;
      copy.id = "nv-tooltip-text-" + ++tooltipCount;
      copy.textContent = text;
      element.appendChild(copy);
      var described = element.getAttribute("aria-describedby");
      element.setAttribute("aria-describedby", (described ? described + " " : "") + copy.id);
    });
  }
  document.addEventListener("htmx:afterSettle", function (event) { describeTooltips(event.detail.elt); });
  describeTooltips(document);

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

  document.addEventListener("htmx:afterRequest", function (event) {
    formSent(event.detail.elt.closest && event.detail.elt.closest("form"));
  });
  // A page brought back with the Back button shows its forms ready again.
  window.addEventListener("pageshow", function () {
    document.querySelectorAll("form[data-submitting]").forEach(formSent);
  });

  // Whether a shortcut's element is on the page for the user: shown, or an item of a
  // closed drop-down whose button is shown.
  function reachable(element) {
    if (element.offsetParent !== null) return true;
    var panel = element.closest("[data-dropdown-panel]");
    if (!panel) return false;
    var trigger = panel.closest("[data-dropdown]").querySelector("[data-dropdown-trigger]");
    return !!trigger && trigger.offsetParent !== null;
  }

  // Keyboard shortcuts: an element with data-keys="mod+s" (mod is Ctrl, or Cmd on a
  // Mac) is clicked when they are pressed.
  document.addEventListener("keydown", function (event) {
    if (!event.key) return;
    // A key without Ctrl, Cmd or Alt types or moves the caret in a field: not a shortcut there.
    var typing = event.target.closest && event.target.closest("input, textarea, select, [contenteditable]");
    if (typing && !event.ctrlKey && !event.metaKey && !event.altKey) return;
    var pressed = [];
    if (event.ctrlKey || event.metaKey) pressed.push("mod");
    if (event.altKey) pressed.push("alt");
    if (event.shiftKey) pressed.push("shift");
    pressed.push(event.key.toLowerCase());
    var combo = pressed.join("+");
    var target = Array.prototype.find.call(document.querySelectorAll("[data-keys]"), function (element) {
      return element.dataset.keys.split(",").map(function (keys) { return keys.trim().toLowerCase(); }).indexOf(combo) !== -1
        && !element.disabled && reachable(element);
    });
    if (!target) return;
    event.preventDefault();
    target.click();
  });

  // The sidebar keeps its scroll position from page to page; on the first visit it
  // scrolls the active item into view.
  function restoreSidebarScroll() {
    var sidebar = document.getElementById("nv-sidebar");
    if (!sidebar) return;
    sidebar.addEventListener("scroll", hideTooltip, { passive: true });
    var saved = sessionStorage.getItem("nv-sidebar-scroll");
    if (saved !== null) {
      sidebar.scrollTop = Number(saved);
      return;
    }
    var active = sidebar.querySelector('[aria-current="page"]');
    if (active) active.scrollIntoView({ block: "nearest" });
  }

  window.addEventListener("pagehide", function () {
    var sidebar = document.getElementById("nv-sidebar");
    if (sidebar) sessionStorage.setItem("nv-sidebar-scroll", String(sidebar.scrollTop));
  });

  document.addEventListener("click", function (event) {
    var target = event.target.closest(
      "[data-theme-choice], [data-density-choice], [data-sidebar-toggle], [data-sidebar-close]"
    );
    if (!target) return;
    // The menu's toggle and the scrim are links for when there is no script; here they
    // open and close the drawer in place instead.
    event.preventDefault();
    if (target.hasAttribute("data-sidebar-toggle")) toggleSidebar(target);
    else if (target.hasAttribute("data-sidebar-close")) openDrawer(false);
    else pickLook(target);
  });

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
    panelFetch(manager, manager.dataset.save, {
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
    if (event.target.closest("a, button, input, label, select, textarea, summary, [data-dropdown-panel], [data-tooltip-trigger]")) return;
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
    if (!element || !element.querySelectorAll || isPageSwap(event)) return;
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

  // Copy buttons: the text in `data-copy`, or the text of the element `data-copy-from`
  // points at. They say what happened in a tooltip and to screen readers, and say so
  // when the browser does not allow copying (pages served over plain HTTP).
  var copyAnnouncer = null;

  function announce(message) {
    if (!copyAnnouncer || !document.contains(copyAnnouncer)) {
      copyAnnouncer = document.createElement("span");
      copyAnnouncer.className = "nv-visually-hidden";
      copyAnnouncer.setAttribute("role", "status");
      copyAnnouncer.setAttribute("aria-live", "polite");
      document.body.appendChild(copyAnnouncer);
    }
    copyAnnouncer.textContent = "";
    setTimeout(function () { copyAnnouncer.textContent = message; }, 30);
  }

  function copyFeedback(button, ok) {
    var message = ok ? button.dataset.copied || "Copied" : button.dataset.copyFailed || "Could not copy";
    var state = ok ? "is-copied" : "is-copy-failed";
    clearTimeout(button.copyTimer);
    button.classList.remove("is-copied", "is-copy-failed");
    button.classList.add(state);
    button.dataset.copyFeedback = message;
    showTooltip({ element: button, text: message, beside: false });
    announce(message);
    button.copyTimer = setTimeout(function () {
      button.classList.remove(state);
      delete button.dataset.copyFeedback;
      hideTooltip();
    }, Number(button.dataset.copiedFor) || 1500);
  }

  document.addEventListener("click", function (event) {
    var button = event.target.closest && event.target.closest("[data-copy], [data-copy-from]");
    if (!button) return;
    var source = button.dataset.copyFrom && document.querySelector(button.dataset.copyFrom);
    var text = source ? source.textContent : button.getAttribute("data-copy");
    if (!navigator.clipboard || text === null) {
      copyFeedback(button, false);
      return;
    }
    navigator.clipboard.writeText(text).then(
      function () { copyFeedback(button, true); },
      function () { copyFeedback(button, false); }
    );
  });

  // Notifications: shown from the JSON the page carries (flashed after a redirect),
  // from `navis:notify` events (an HTMX response's HX-Trigger header), and when a
  // request fails. Each goes away after its duration unless pointed at.
  function notificationArea() {
    return document.querySelector(".nv-notifications");
  }

  function notify(notification) {
    var area = notificationArea();
    if (!area) return;
    // The area is a popover in the top layer, above any open dialog; shown again so it also
    // lands above a dialog opened after it.
    if (area.showPopover) {
      if (area.matches(":popover-open")) area.hidePopover();
      area.showPopover();
    }
    var item = document.createElement("div");
    item.className = "nv-notification";
    if (notification.status) item.dataset.status = notification.status;
    if (notification.size) item.dataset.size = notification.size;
    // The server sends an icon; a notification made here takes its status's icon from the page.
    var icons = document.getElementById("nv-status-icons");
    var statusIcon = icons && notification.status && icons.content.querySelector('[data-status="' + notification.status + '"]');
    if (notification.icon || statusIcon) {
      var icon = document.createElement("span");
      icon.className = "nv-notification-icon";
      if (notification.icon) icon.innerHTML = notification.icon; // inline SVG made by the server
      else icon.appendChild(statusIcon.firstElementChild.cloneNode(true));
      item.appendChild(icon);
    }
    var text = document.createElement("div");
    text.className = "nv-notification-text";
    var title = document.createElement("p");
    title.className = "nv-notification-title";
    title.textContent = notification.title;
    text.appendChild(title);
    if (notification.body) {
      var body = document.createElement("p");
      body.className = "nv-notification-body";
      body.textContent = notification.body;
      text.appendChild(body);
    }
    // A link the notice leads to.
    if (notification.link && notification.link.url) {
      var link = document.createElement("a");
      link.className = "nv-notification-action";
      link.href = notification.link.url;
      link.textContent = notification.link.label;
      text.appendChild(link);
    }
    // A button that does something.
    if (notification.action) {
      var act = document.createElement("button");
      act.type = "button";
      act.className = "nv-notification-action";
      act.textContent = notification.action.label;
      act.addEventListener("click", function () {
        dismiss(item);
        notification.action.run();
      });
      text.appendChild(act);
    }
    item.appendChild(text);
    var close = document.createElement("button");
    close.type = "button";
    close.className = "nv-notification-close";
    close.setAttribute("aria-label", area.dataset.closeLabel || "Close");
    close.innerHTML = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M18 6 6 18M6 6l12 12" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/></svg>';
    close.addEventListener("click", function () { dismiss(item); });
    item.appendChild(close);
    area.appendChild(item);

    if (notification.duration) {
      var left = notification.duration;
      var started = Date.now();
      var timer = setTimeout(function () { dismiss(item); }, left);
      item.addEventListener("mouseenter", function () {
        clearTimeout(timer);
        left -= Date.now() - started;
      });
      item.addEventListener("mouseleave", function () {
        started = Date.now();
        timer = setTimeout(function () { dismiss(item); }, Math.max(left, 1000));
      });
    }
    return item;
  }

  function dismiss(item) {
    item.classList.add("is-leaving");
    setTimeout(function () { item.remove(); }, 200);
  }

  function readJson(id) {
    var element = document.getElementById(id);
    if (!element) return null;
    try {
      return JSON.parse(element.textContent);
    } catch (error) {
      return null;
    }
  }

  document.addEventListener("navis:notify", function (event) {
    (event.detail.notifications || []).forEach(notify);
  });

  function failed(texts, status) {
    if (!texts) return;
    var text = (status && texts[String(status)]) || texts["default"];
    // The app asked for no notification for this status, and handles it itself.
    if (!text || text.hidden) return;
    notify({ title: text.title, body: text.body, status: "danger", duration: 6000,
      icon: '<svg class="nv-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><circle cx="12" cy="12" r="10"/><path d="m15 9-6 6M9 9l6 6"/></svg>' });
  }

  document.addEventListener("htmx:responseError", function (event) {
    var xhr = event.detail.xhr;
    // A form whose page went stale gets a 403 marked by this header; it isn't a refusal, so it
    // gets the general notice, not the one for a 403.
    var stale = xhr.getResponseHeader("X-CSRF-Error") === "token-mismatch";
    failed(readJson("nv-error-notifications"), stale ? null : xhr.status);
  });

  document.addEventListener("htmx:sendError", function () {
    var texts = readJson("nv-error-notifications");
    if (texts) failed({ "default": texts.offline }, null);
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

  // Folding: plain <details>. One with `data-persist` opens or closes as the user last left
  // it in this browser, under that key.
  function restoreFolds(scope) {
    scope.querySelectorAll("details[data-persist]").forEach(function (details) {
      var saved = localStorage.getItem(details.dataset.persist);
      if (saved) details.open = saved === "open";
    });
  }

  // `toggle` doesn't bubble: caught while capturing.
  document.addEventListener("toggle", function (event) {
    var details = event.target;
    if (details.tagName !== "DETAILS" || !details.dataset.persist) return;
    localStorage.setItem(details.dataset.persist, details.open ? "open" : "closed");
  }, true);
  document.addEventListener("htmx:afterSettle", function (event) {
    if (!isPageSwap(event)) restoreFolds(event.detail.elt);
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

  // A button with `data-notify` shows the notification its JSON describes.
  document.addEventListener("click", function (event) {
    var button = event.target.closest && event.target.closest("[data-notify]");
    if (!button) return;
    try {
      notify(JSON.parse(button.dataset.notify));
    } catch (error) {
      // Not JSON: nothing to show.
    }
  });

  // A morph never overwrites what the user is typing in the field they are in (the
  // list's search box while its results arrive). Set here once, because a morph's
  // options written in the markup (`morph:{…}`) are read with eval, which the
  // panel's policy forbids.
  if (window.Idiomorph) window.Idiomorph.defaults.ignoreActiveValue = true;
  // That setting also keeps the focused element's content as it was, so a pressed
  // button would keep its old label: only a field being typed in stays focused.
  document.addEventListener("htmx:beforeSwap", function () {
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

  // Leaving a form with changes not saved asks first, when the panel and the form say so
  // (`data-unsaved-alert`). A form has changes when what it would send differs from what it held
  // when it arrived, or when it came back with what is wrong: what it holds isn't saved yet. The
  // current password isn't a change: the browser fills it in by itself.
  function formState(form) {
    var parts = [];
    var given = form.querySelector('input[autocomplete="current-password"]');
    new FormData(form).forEach(function (value, name) {
      if (name === "_token" || (given && name === given.name)) return;
      parts.push(name + "=" + (typeof value === "string" ? value : value.name + ":" + value.size));
    });
    return parts.join("&");
  }
  function watchUnsaved(root) {
    var forms = root.matches && root.matches("form[data-unsaved-alert]") ? [root] : [];
    if (root.querySelectorAll) forms = forms.concat(Array.prototype.slice.call(root.querySelectorAll("form[data-unsaved-alert]")));
    // After the selects and calendars of the same settling have set up.
    setTimeout(function () {
      forms.forEach(function (form) {
        form.unsavedFrom = formState(form);
        form.unsavedSending = false;
        form.unsavedRejected = !!form.querySelector(".nv-field.is-invalid, .nv-callout[data-color='danger']");
      });
    }, 0);
  }
  function hasChanges(form) {
    if (!form || !document.contains(form) || form.unsavedSending || form.unsavedFrom === undefined) return false;
    return form.unsavedRejected || formState(form) !== form.unsavedFrom;
  }
  // The form with changes the user would leave: the one in an open dialog first, else the page's.
  function unsavedForm(within) {
    var forms = (within || document).querySelectorAll("form[data-unsaved-alert]");
    for (var i = forms.length - 1; i >= 0; i--) if (hasChanges(forms[i])) return forms[i];
    return null;
  }
  document.addEventListener("DOMContentLoaded", function () { watchUnsaved(document); });
  if (document.readyState !== "loading") watchUnsaved(document);
  document.addEventListener("htmx:afterSettle", function (event) {
    if (event.detail.elt) watchUnsaved(event.detail.elt);
  });
  // A form being sent leaves on purpose; if it comes back, it is watched again. A form the
  // browser sends itself, such as the record's delete, leaves the page on purpose too.
  var sendingAway = false;
  document.addEventListener("submit", function (event) {
    var form = event.target;
    if (form.matches && form.matches("form[data-unsaved-alert]")) form.unsavedSending = true;
    if (form.matches && !form.matches("[hx-post], [hx-get], [data-hx-post], [data-hx-get]")) sendingAway = true;
  });
  window.addEventListener("pageshow", function () { sendingAway = false; });
  document.addEventListener("htmx:responseError", function (event) {
    var form = event.detail.elt && event.detail.elt.closest && event.detail.elt.closest("form[data-unsaved-alert]");
    if (form) form.unsavedSending = false;
  });
  document.addEventListener("htmx:sendError", function (event) {
    var form = event.detail.elt && event.detail.elt.closest && event.detail.elt.closest("form[data-unsaved-alert]");
    if (form) form.unsavedSending = false;
  });
  // What the panel's question says for a form with changes.
  function unsavedAsking(form, then) {
    return {
      heading: form.dataset.unsavedAlert,
      description: form.dataset.unsavedDescription,
      label: form.dataset.unsavedLabel,
      // A warning, with the warning sign, whatever asked.
      tone: "warning",
      then: function () {
        form.unsavedFrom = formState(form);
        form.unsavedRejected = false;
        if (then) then();
      },
    };
  }
  // A form sent back with what is wrong shows where: its first field with a problem comes into
  // view and takes the focus (a select with search through its list's box), else its summary
  // comes into view. A long form in a dialog would otherwise stay scrolled at its buttons.
  document.addEventListener("htmx:afterSettle", function (event) {
    var xhr = event.detail.xhr;
    var root = event.detail.elt;
    if (!xhr || xhr.status !== 422 || !root || !root.querySelector) return;
    var form = root.matches("form") ? root : root.querySelector("form");
    if (!form) return;
    var box = form.querySelector(".nv-field.is-invalid");
    if (!box) {
      var summary = form.querySelector('.nv-callout[data-color="danger"]');
      if (summary) summary.scrollIntoView({ block: "nearest" });
      return;
    }
    box.scrollIntoView({ block: "center" });
    // After the selects are set up, which this same settling starts.
    setTimeout(function () {
      var field = box.querySelector('[aria-invalid="true"], input:not([type="hidden"]), select, textarea');
      if (!field) return;
      if (field.tomselect) field.tomselect.focus();
      else field.focus({ preventScroll: true });
    }, 0);
  });
  window.addEventListener("beforeunload", function (event) {
    if (sendingAway || !unsavedForm()) return;
    event.preventDefault();
    event.returnValue = "";
  });
  // Links inside the panel ask in the panel's dialog; "Confirm" leaves the changes and follows
  // the link.
  document.addEventListener("click", function (event) {
    var link = event.target.closest && event.target.closest("a[href]");
    if (!link || link.target === "_blank" || event.ctrlKey || event.metaKey || event.shiftKey) return;
    // A part of this page, such as a form's tab or a field named in the list of what is wrong.
    if (link.getAttribute("href").charAt(0) === "#") return;
    // A related list's tab opens in place and leaves the form as it is.
    if (link.hasAttribute("data-related-tab") && window.htmx) return;
    var form = unsavedForm();
    if (!form) return;
    // The form's Cancel (`data-unsaved-skip`) leaves the changes on purpose: nothing to ask.
    if (link.hasAttribute("data-unsaved-skip")) {
      form.unsavedFrom = formState(form);
      form.unsavedRejected = false;
      return;
    }
    if (askToConfirm(link, unsavedAsking(form))) {
      event.preventDefault();
      event.stopImmediatePropagation();
    }
  }, true);

  // A text with a form per count, separated by bars as the panel's translations write them
  // ("1 record selected|:count records selected"), in the form the page's language takes.
  function countForm(forms, count) {
    var list = (forms || "").split("|");
    var kind = new Intl.PluralRules(document.documentElement.lang || "en").select(count);
    var index = list.length < 3 ? (kind === "one" ? 0 : 1) : kind === "one" ? 0 : kind === "few" ? 1 : 2;
    return list[Math.min(index, list.length - 1)].replace(/:count/g, String(count));
  }

  // Selecting rows for bulk actions: the bar shows while any row is checked and says
  // how many; the header's box checks or clears the page.
  function syncBulk(list) {
    var bar = list && list.querySelector("[data-bulk]");
    if (!bar) return;
    var rows = list.querySelectorAll("[data-select-row]");
    var checked = list.querySelectorAll("[data-select-row]:checked").length;
    // At the table's limit, the other rows cannot be added.
    var max = Number(bar.dataset.maxSelectable) || Infinity;
    rows.forEach(function (box) { box.disabled = !box.checked && checked >= max; });
    bar.hidden = checked === 0;
    var count = bar.querySelector("[data-bulk-count]");
    if (count) count.textContent = countForm(count.dataset.forms, checked);
    var all = list.querySelector("[data-select-all]");
    if (all) {
      all.checked = checked > 0 && checked === rows.length;
      all.indeterminate = checked > 0 && checked < rows.length;
    }
  }
  document.addEventListener("change", function (event) {
    var target = event.target;
    if (!target.matches || !target.matches("[data-select-row], [data-select-all]")) return;
    var list = target.closest(".nv-list");
    if (target.matches("[data-select-all]")) {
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
  document.addEventListener("htmx:afterSettle", function () { syncAllBulk(document); });
  syncAllBulk(document);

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

  // Drop-down menus: a trigger opens the panel beside it (flipping above when there
  // is no room below); arrow keys move through the items, Escape and clicks outside
  // close it, and the focus goes back to the trigger.
  // Every menu is a `<details>` whose `<summary>` is the trigger, so it opens without this
  // script too; here it is opened and closed by this script, not by the browser.
  function dropdownOf(element) {
    return element && element.closest ? element.closest("[data-dropdown]") : null;
  }

  function dropdownTrigger(dropdown) {
    return dropdown.querySelector("summary[data-dropdown-trigger]");
  }

  function isOpen(dropdown) {
    return dropdown.open;
  }

  function placeDropdown(dropdown) {
    var trigger = dropdown.querySelector("[data-dropdown-trigger]");
    var panel = dropdown.querySelector("[data-dropdown-panel]");
    var box = trigger.getBoundingClientRect();
    var placement = dropdown.dataset.placement || "bottom-start";
    var above = placement.indexOf("top") === 0;
    var room = { below: window.innerHeight - box.bottom, above: box.top };
    if (!above && room.below < panel.offsetHeight + 12 && room.above > room.below) above = true;
    if (above && room.above < panel.offsetHeight + 12 && room.below > room.above) above = false;
    var rtl = getComputedStyle(dropdown).direction === "rtl";
    var end = placement.slice(-3) === "end";
    if (rtl) end = !end;
    var left = end ? box.right - panel.offsetWidth : box.left;
    // The window's width without its scroll bar.
    var width = document.documentElement.clientWidth;
    left = Math.max(8, Math.min(left, width - panel.offsetWidth - 8));
    var top = above ? box.top - panel.offsetHeight - 6 : box.bottom + 6;
    // A fixed panel is placed against the window, unless an ancestor has a transform,
    // filter or backdrop-filter: then against that ancestor. Measure where 0,0 lands and place from there.
    panel.style.left = "0px";
    panel.style.top = "0px";
    var origin = panel.getBoundingClientRect();
    panel.style.left = left - origin.left + "px";
    panel.style.top = top - origin.top + "px";
  }

  // The items arrows move between: a folding row's summary too, and what it shows only
  // while it is open.
  function menuItems(dropdown) {
    return Array.prototype.filter.call(
      dropdown.querySelectorAll('[data-dropdown-panel] :is([role="menuitem"], [role="menuitemradio"], [role="menuitemcheckbox"], summary)'),
      function (item) { return !item.disabled && item.getClientRects().length > 0; }
    );
  }

  function openDropdown(dropdown, focusFirst) {
    document.querySelectorAll("[data-dropdown].is-open").forEach(function (other) {
      if (other !== dropdown) closeDropdown(other, false);
    });
    dropdown.open = true;
    dropdown.classList.add("is-open");
    // The trigger's tooltip would cover the menu.
    hideTooltip();
    var trigger = dropdownTrigger(dropdown);
    if (trigger) trigger.setAttribute("aria-expanded", "true");
    placeDropdown(dropdown);
    if (focusFirst) {
      var items = menuItems(dropdown);
      if (items.length) {
        items[0].focus();
      } else {
        // A panel of fields, such as the column manager, has no menu items: the keyboard goes
        // to its first field, and Escape brings it back to the trigger.
        var field = firstField(dropdown);
        if (field) field.focus();
      }
    }
  }

  // The first field of a panel, else its first button: the column manager's Reset comes
  // before its boxes, and shouldn't be what Enter presses next.
  function firstField(dropdown) {
    var usable = function (selector) {
      return Array.prototype.find.call(dropdown.querySelectorAll("[data-dropdown-panel] " + selector), function (field) {
        return !field.disabled && field.getClientRects().length > 0;
      });
    };
    return usable(":is(input:not([type=hidden]), select, textarea)") || usable(":is(button, a[href])");
  }

  function closeDropdown(dropdown, refocus) {
    if (!isOpen(dropdown)) return;
    dropdown.open = false;
    dropdown.classList.remove("is-open");
    var trigger = dropdownTrigger(dropdown);
    if (trigger) {
      trigger.setAttribute("aria-expanded", "false");
      if (refocus) trigger.focus();
    }
  }

  function setUpDropdowns(scope) {
    scope.querySelectorAll("[data-dropdown]").forEach(function (dropdown) {
      var trigger = dropdownTrigger(dropdown);
      var panel = dropdown.querySelector("[data-dropdown-panel]");
      if (!trigger || !panel) return;
      if (!panel.id) panel.id = "nv-dd-" + Math.random().toString(36).slice(2, 9);
      // A menu of items, or a panel of fields (`role="dialog"`), such as the column manager.
      trigger.setAttribute("aria-haspopup", panel.getAttribute("role") === "dialog" ? "dialog" : "menu");
      trigger.setAttribute("aria-expanded", "false");
      trigger.setAttribute("aria-controls", panel.id);
    });
  }

  // A click doesn't focus a menu's trigger, so no browser draws a focus ring on it for a
  // click; the keyboard still focuses it and shows the ring.
  document.addEventListener("mousedown", function (event) {
    if (event.target.closest && event.target.closest("summary[data-dropdown-trigger]")) event.preventDefault();
  });

  document.addEventListener("click", function (event) {
    var trigger = event.target.closest && event.target.closest("[data-dropdown-trigger]");
    var dropdown = dropdownOf(event.target);
    if (trigger) {
      var parent = dropdownOf(trigger);
      event.preventDefault();
      if (!isOpen(parent)) {
        openDropdown(parent, event.detail === 0);
        showFilterPane(parent, null);
        // Opened by a click, a menu's panel takes the focus its trigger didn't (above), so the
        // arrow keys work without a focus ring showing.
        if (event.detail !== 0) {
          parent.querySelector("[data-dropdown-panel]").focus({ preventScroll: true, focusVisible: false });
        }
      } else {
        closeDropdown(parent, false);
      }
      return;
    }
    // A click on what a widget took out of the page as it handled it (a calendar redraws its
    // days) was inside, wherever it was.
    if (!event.target.isConnected) return;
    // A click on an item closes its menu; a click outside closes every menu.
    document.querySelectorAll("[data-dropdown].is-open").forEach(function (open) {
      if (open !== dropdown || event.target.closest('[role="menuitem"]')) closeDropdown(open, false);
    });
  });

  document.addEventListener("keydown", function (event) {
    var dropdown = dropdownOf(document.activeElement);
    if (!dropdown) return;
    var panel = dropdown.querySelector("[data-dropdown-panel]");
    var items = menuItems(dropdown);
    var index = items.indexOf(document.activeElement);
    if (event.key === "Escape" && isOpen(dropdown)) {
      event.preventDefault();
      closeDropdown(dropdown, true);
    } else if ((event.key === "ArrowDown" || event.key === "ArrowUp") && !event.target.closest("input, select, textarea")) {
      // Fields in a panel, such as a filter's, keep their own arrows.
      event.preventDefault();
      if (!isOpen(dropdown)) {
        openDropdown(dropdown, false);
        items = menuItems(dropdown);
      }
      if (!items.length) return;
      var step = event.key === "ArrowDown" ? 1 : -1;
      items[(index + step + items.length) % items.length].focus();
    } else if ((event.key === "Home" || event.key === "End") && index !== -1) {
      event.preventDefault();
      items[event.key === "Home" ? 0 : items.length - 1].focus();
    } else if (event.key === "Tab" && isOpen(dropdown) && panel.getAttribute("role") !== "dialog") {
      // A menu closes on Tab; a panel of fields, such as a filter's, is moved through.
      closeDropdown(dropdown, false);
    }
  });

  // The focus moving out of a panel of fields closes it.
  document.addEventListener("focusin", function (event) {
    document.querySelectorAll("[data-dropdown].is-open").forEach(function (open) {
      if (!open.contains(event.target)) closeDropdown(open, false);
    });
  });

  window.addEventListener("resize", function () {
    document.querySelectorAll("[data-dropdown].is-open").forEach(placeDropdown);
  });
  // Lists swapped in by HTMX bring new menus. A menu open while its list is swapped, such as
  // a filter's being changed, stays open.
  var openBeforeSwap = [];
  var focusBeforeSwap = null;
  document.addEventListener("htmx:beforeSwap", function () {
    // A morph leaves a `<details>` element's `open` alone: a menu that can't be found again
    // after the swap is closed before it.
    document.querySelectorAll("[data-dropdown].is-open:not([id])").forEach(function (open) {
      closeDropdown(open, false);
    });
    openBeforeSwap = Array.prototype.map.call(document.querySelectorAll("[data-dropdown].is-open[id]"), function (open) {
      var pane = open.querySelector(".is-pane [data-filter-entry][open]");
      return { id: open.id, pane: pane && pane.dataset.filterEntry };
    });
    var focused = document.activeElement;
    var holder = focused && focused.id && dropdownOf(focused);
    focusBeforeSwap = holder ? { id: focused.id, dropdown: holder.id } : null;
  });
  document.addEventListener("htmx:afterSettle", function (event) {
    // A new page is set up whole when it is ready, and its menus reopened after.
    if (isPageSwap(event)) return;
    setUpDropdowns(event.detail.elt || document);
    showKeyHints(event.detail.elt || document);
    reopenMenus();
  });
  function reopenMenus() {
    openBeforeSwap.forEach(function (open) {
      // A filter set from the menu stays in the menu, on its form, though it now has a chip.
      var dropdown = document.getElementById(open.id);
      if (!dropdown) return;
      openDropdown(dropdown, false);
      if (open.pane) showFilterPane(dropdown, open.pane);
    });
    openBeforeSwap = [];
    var field = focusBeforeSwap && fieldAfterSwap(focusBeforeSwap);
    if (field && field !== document.activeElement) field.focus();
    focusBeforeSwap = null;
  }

  // The field that had the focus, in the same menu. A filter's fields in the menu take ids of
  // their own once it is set (its chip has the plain ones), so the other spelling is tried too.
  // Each list's ids start with its own prefix (`data-ids`).
  function fieldAfterSwap(was) {
    var dropdown = document.getElementById(was.dropdown);
    if (!dropdown) return null;
    var list = dropdown.closest("[data-ids]");
    var own = list ? list.dataset.ids : "nv-";
    var plain = own + "filter-", menu = own + "filter-menu-";
    var ids = [was.id];
    if (was.id.indexOf(menu) === 0) ids.push(plain + was.id.slice(menu.length));
    else if (was.id.indexOf(plain) === 0) ids.push(menu + was.id.slice(plain.length));
    for (var i = 0; i < ids.length; i++) {
      var field = document.getElementById(ids[i]);
      if (field && dropdown.contains(field)) return field;
    }
    return null;
  }

  // A range's two boxes apply together: when the user leaves its form having changed them
  // (Enter and its Apply button send it too).
  document.addEventListener("focusout", function (event) {
    var form = event.target.closest && event.target.closest("form[data-filter-apply-on-leave]");
    if (!form || (event.relatedTarget && form.contains(event.relatedTarget))) return;
    var typed = Array.prototype.some.call(form.querySelectorAll("input[name]:not([type=hidden])"), function (input) {
      return input.value !== input.defaultValue;
    });
    var picked = Array.prototype.some.call(form.querySelectorAll("select"), function (select) {
      return Array.prototype.some.call(select.options, function (option) {
        return option.selected !== option.defaultSelected;
      });
    });
    if (typed || picked) form.requestSubmit();
  });

  // The filter menu: a list of the table's filters, each folding out its form. Here the form
  // of the one picked takes the list's place instead (`is-pane`), and the others fold away.
  function showFilterPane(dropdown, name) {
    var menu = dropdown.querySelector("[data-filter-menu]");
    if (!menu) return;
    menu.classList.toggle("is-pane", Boolean(name));
    menu.querySelectorAll("details[data-filter-entry]").forEach(function (entry) {
      entry.open = entry.dataset.filterEntry === name;
    });
    placeDropdown(dropdown);
  }

  document.addEventListener("click", function (event) {
    var open = event.target.closest && event.target.closest("[data-filter-open]");
    var back = event.target.closest && event.target.closest("[data-filter-back]");
    if (!open && !back) return;
    // A filter's `<summary>` folds out its form without the script; here the form takes the
    // list's place.
    event.preventDefault();
    var dropdown = dropdownOf(event.target);
    if (back) {
      var from = back.closest("[data-filter-entry]").dataset.filterEntry;
      showFilterPane(dropdown, null);
      var item = dropdown.querySelector('[data-filter-open="' + from + '"]');
      if (item) item.focus();
      return;
    }
    var name = open.dataset.filterOpen;
    var list = dropdown.closest(".nv-list");
    var chip = list && list.querySelector('[data-filter-chip="' + name + '"]');
    if (chip) {
      closeDropdown(dropdown, false);
      openDropdown(chip, false);
      var first = chip.querySelector("[data-dropdown-panel] input:not([type=hidden])");
      if (first) first.focus();
      return;
    }
    showFilterPane(dropdown, name);
    var field = dropdown.querySelector('[data-filter-pane="' + name + '"] input:not([type=hidden])');
    if (field) field.focus();
  });

  // A list's "Attach" waits for a record to link; without the script it is always there.
  function settleAttach(form) {
    var select = form.querySelector("select");
    var button = form.querySelector("[data-attach-submit]");
    if (select && button) button.disabled = select.selectedOptions.length === 0;
  }
  document.addEventListener("change", function (event) {
    var form = event.target.closest && event.target.closest("form[data-attach]");
    if (form) settleAttach(form);
  });
  document.addEventListener("htmx:load", function (event) {
    var root = event.detail.elt;
    if (!root || !root.querySelectorAll) return;
    if (root.matches && root.matches("form[data-attach]")) settleAttach(root);
    root.querySelectorAll("form[data-attach]").forEach(settleAttach);
  });

  // A long list of filters is searched by name.
  document.addEventListener("input", function (event) {
    var find = event.target.closest && event.target.closest("[data-filter-find]");
    if (!find) return;
    var words = find.value.trim().toLowerCase();
    find.closest("[data-filter-menu]").querySelectorAll("[data-filter-entry]").forEach(function (entry) {
      var label = entry.querySelector(".nv-filter-item-label");
      entry.hidden = words !== "" && label.textContent.toLowerCase().indexOf(words) === -1;
    });
  });
  window.addEventListener("scroll", function () {
    document.querySelectorAll("[data-dropdown].is-open").forEach(placeDropdown);
  }, { passive: true, capture: true });

  // Modal dialogs on <dialog>: opened by data-modal-open, Navis.openModal or an HTMX
  // `navis:open-modal` event; the focus returns to what opened them.
  var modalOpeners = new WeakMap();

  function openModal(id, opener) {
    var dialog = document.getElementById(id);
    if (!dialog || dialog.open || typeof dialog.showModal !== "function") return;
    modalOpeners.set(dialog, opener || document.activeElement);
    // The page behind stops scrolling and its scroll bar goes; it keeps the bar's room so it
    // doesn't shift sideways. Measured by the first dialog, while the bar is still there.
    if (!document.querySelector("dialog.nv-modal[open]")) {
      root.style.setProperty("--nv-scrollbar", Math.max(0, window.innerWidth - root.clientWidth) + "px");
    }
    dialog.showModal();
    // Its text areas could only be measured once it shows.
    dialog.querySelectorAll("textarea[data-autosize]").forEach(autosize);
    // The browser focuses the first control, the close button; the window takes the
    // focus instead, unless a control asks for it with autofocus.
    var window_ = dialog.querySelector(".nv-modal-window");
    var wanted = dialog.querySelector("[autofocus]");
    if (wanted && wanted.tomselect) focusClosed(wanted.tomselect);
    else if (window_ && document.activeElement !== wanted) window_.focus({ preventScroll: true });
  }

  function closeModal(dialog) {
    if (dialog && dialog.open) dialog.close();
  }

  document.addEventListener("click", function (event) {
    var opener = event.target.closest && event.target.closest("[data-modal-open]");
    if (opener) {
      event.preventDefault();
      openModal(opener.dataset.modalOpen, opener);
      return;
    }
    var closer = event.target.closest && event.target.closest("[data-modal-close]");
    if (closer) {
      if (!askBeforeClosing(closer.closest("dialog"))) closeModal(closer.closest("dialog"));
      return;
    }
    // A click on the dimmed page around the window: the window itself is the dialog's child, so
    // a click whose target is the dialog landed on its backdrop.
    var dialog = event.target;
    var pressedHere = pressedOn === dialog;
    pressedOn = null;
    // A drag that started in the window, selecting text, and ended beside it is no click away.
    if (dialog.tagName === "DIALOG" && pressedHere && dialog.hasAttribute("data-close-on-backdrop")) {
      var box = (dialog.querySelector(".nv-modal-window") || dialog).getBoundingClientRect();
      var inside = event.clientX >= box.left && event.clientX <= box.right && event.clientY >= box.top && event.clientY <= box.bottom;
      if (!inside && !askBeforeClosing(dialog)) closeModal(dialog);
    }
  });

  var pressedOn = null;
  document.addEventListener("mousedown", function (event) {
    pressedOn = event.target;
  }, true);

  // A dialog whose form has changes asks before it closes, by its button, a click beside it
  // or Escape; "Confirm" closes it and drops the changes.
  function askBeforeClosing(dialog) {
    var form = dialog && unsavedForm(dialog);
    if (!form) return false;
    var closer = dialog.querySelector("[data-modal-close]");
    if (!closer) return false;
    return askToConfirm(closer, unsavedAsking(form));
  }

  document.addEventListener("cancel", function (event) {
    if (event.target.hasAttribute && event.target.hasAttribute("data-keep-on-escape")) {
      event.preventDefault();
      return;
    }
    if (event.target.tagName === "DIALOG" && askBeforeClosing(event.target)) event.preventDefault();
  }, true);

  document.addEventListener("close", function (event) {
    var dialog = event.target;
    if (dialog.tagName !== "DIALOG") return;
    var opener = modalOpeners.get(dialog);
    if (opener && document.contains(opener) && opener.focus) opener.focus();
  }, true);

  // File fields: a chosen or dropped file shows as a row with its picture or kind, its name and
  // size, and can be taken back; a stored file can be marked to be removed on save, and kept again.
  function fileSize(bytes) {
    var lang = document.documentElement.lang || "en";
    var units = [["gigabyte", 1e9], ["megabyte", 1e6], ["kilobyte", 1e3]];
    for (var i = 0; i < units.length; i++) {
      if (bytes >= units[i][1]) {
        return new Intl.NumberFormat(lang, { style: "unit", unit: units[i][0], maximumFractionDigits: 1 }).format(bytes / units[i][1]);
      }
    }
    return new Intl.NumberFormat(lang, { style: "unit", unit: "byte", unitDisplay: "long" }).format(bytes);
  }
  // A field of several files keeps what was chosen so far: choosing or dropping more adds to it,
  // and each can be taken back. The input always holds the whole list.
  function chooseFiles(box, files, adding) {
    var input = box.querySelector("[data-upload-input]");
    var chosen = adding ? (box.chosenFiles || []).slice() : [];
    Array.prototype.forEach.call(files, function (file) {
      var again = chosen.some(function (other) {
        return other.name === file.name && other.size === file.size && other.lastModified === file.lastModified;
      });
      if (!again) chosen.push(file);
    });
    var transfer = new DataTransfer();
    chosen.forEach(function (file) { transfer.items.add(file); });
    input.files = transfer.files;
    box.chosenFiles = chosen;
    var list = box.querySelector("[data-upload-chosen-list]");
    list.querySelectorAll("img[src]").forEach(function (image) { URL.revokeObjectURL(image.src); });
    list.textContent = "";
    chosen.forEach(function (file, index) {
      var row = box.querySelector("[data-upload-chosen-template]").content.firstElementChild.cloneNode(true);
      row.querySelector("[data-upload-name]").textContent = file.name;
      row.querySelector("[data-upload-size]").textContent = fileSize(file.size);
      row.querySelector("[data-upload-unchoose]").dataset.index = String(index);
      var picture = /^image\/(png|jpeg|gif|webp|avif)$/.test(file.type);
      var preview = row.querySelector("[data-upload-preview]");
      preview.hidden = !picture;
      row.querySelector("[data-upload-doc]").hidden = picture;
      if (picture) preview.src = URL.createObjectURL(file);
      else row.querySelector("[data-upload-ext]").textContent = (file.name.split(".").pop() || "").toUpperCase().slice(0, 4);
      list.appendChild(row);
    });
  }
  document.addEventListener("click", function (event) {
    var button = event.target.closest && event.target.closest("[data-upload-unchoose]");
    if (!button) return;
    var box = button.closest("[data-upload]");
    var rest = (box.chosenFiles || []).filter(function (_, index) { return String(index) !== button.dataset.index; });
    chooseFiles(box, rest, false);
    box.querySelector("[data-upload-input]").focus();
  });
  function showChosenFile(box) {
    if (box.matches("[data-upload-many]")) {
      chooseFiles(box, box.querySelector("[data-upload-input]").files, false);
      return;
    }
    var input = box.querySelector("[data-upload-input]");
    var chosen = box.querySelector("[data-upload-chosen]");
    var current = box.querySelector("[data-upload-current]");
    var preview = chosen.querySelector("[data-upload-preview]");
    var file = input.files && input.files[0];
    if (preview.getAttribute("src")) {
      URL.revokeObjectURL(preview.src);
      preview.removeAttribute("src");
    }
    chosen.hidden = !file;
    box.querySelector("[data-upload-drop]").hidden = Boolean(file);
    if (current) current.hidden = Boolean(file);
    if (!file) return;
    chosen.querySelector("[data-upload-name]").textContent = file.name;
    chosen.querySelector("[data-upload-size]").textContent = fileSize(file.size);
    var picture = /^image\/(png|jpeg|gif|webp|avif)$/.test(file.type);
    preview.hidden = !picture;
    chosen.querySelector("[data-upload-doc]").hidden = picture;
    if (picture) preview.src = URL.createObjectURL(file);
    else chosen.querySelector("[data-upload-ext]").textContent = (file.name.split(".").pop() || "").toUpperCase().slice(0, 4);
  }
  document.addEventListener("change", function (event) {
    var target = event.target;
    if (!target.matches) return;
    if (target.matches("[data-upload-input]")) {
      var box = target.closest("[data-upload]");
      if (box.matches("[data-upload-many]")) chooseFiles(box, target.files, true);
      else showChosenFile(box);
    }
    if (target.matches("[data-upload-remove]")) {
      var row = target.closest("[data-upload-current]");
      row.classList.toggle("is-removed", target.checked);
      row.querySelector("[data-upload-removed-note]").hidden = !target.checked;
      row.querySelector("[data-upload-remove-label]").hidden = target.checked;
      row.querySelector("[data-upload-keep-label]").hidden = !target.checked;
    }
  });
  document.addEventListener("click", function (event) {
    var clear = event.target.closest && event.target.closest("[data-upload-clear]");
    if (!clear) return;
    var box = clear.closest("[data-upload]");
    var input = box.querySelector("[data-upload-input]");
    input.value = "";
    showChosenFile(box);
    input.focus();
  });
  ["dragenter", "dragover"].forEach(function (type) {
    document.addEventListener(type, function (event) {
      var drop = event.target.closest && event.target.closest("[data-upload-drop]");
      if (!drop) return;
      event.preventDefault();
      drop.classList.add("is-over");
    });
  });
  ["dragleave", "drop"].forEach(function (type) {
    document.addEventListener(type, function (event) {
      var drop = event.target.closest && event.target.closest("[data-upload-drop]");
      if (!drop) return;
      event.preventDefault();
      drop.classList.remove("is-over");
      if (type === "drop" && event.dataTransfer && event.dataTransfer.files.length) {
        var box = drop.closest("[data-upload]");
        if (box.matches("[data-upload-many]")) {
          chooseFiles(box, event.dataTransfer.files, true);
        } else {
          drop.querySelector("[data-upload-input]").files = event.dataTransfer.files;
          showChosenFile(box);
        }
      }
    });
  });

  // A form sent back with what is wrong is a new form: the files chosen in the one sent, and the
  // files marked to be removed, are put back into it.
  var keptUploads = null;
  document.addEventListener("htmx:beforeSwap", function (event) {
    var form = event.detail.target;
    keptUploads = null;
    if (!form || !form.matches || !form.matches("#nv-dialog-form, #nv-page-form")) return;
    keptUploads = { id: form.id, files: {}, removed: [] };
    form.querySelectorAll("[data-upload-input]").forEach(function (input) {
      if (input.files && input.files.length) keptUploads.files[input.name] = input.files;
    });
    form.querySelectorAll("[data-upload-remove]:checked").forEach(function (box) {
      keptUploads.removed.push(box.value);
    });
  });
  document.addEventListener("htmx:afterSwap", function () {
    if (!keptUploads) return;
    var form = document.getElementById(keptUploads.id);
    var kept = keptUploads;
    keptUploads = null;
    if (!form) return;
    form.querySelectorAll("[data-upload-input]").forEach(function (input) {
      if (!kept.files[input.name]) return;
      input.files = kept.files[input.name];
      showChosenFile(input.closest("[data-upload]"));
    });
    form.querySelectorAll("[data-upload-remove]").forEach(function (box) {
      if (kept.removed.indexOf(box.value) === -1) return;
      box.checked = true;
      box.dispatchEvent(new Event("change", { bubbles: true }));
    });
  });

  // Words added one by one: Enter or a comma turns what was typed into a chip, Backspace in the
  // empty box takes the last one back, and pasted words separated by commas or lines each become
  // one. A word already there blinks instead of coming twice.
  function addTag(box, text) {
    var value = text.trim();
    if (!value) return;
    var same = Array.prototype.find.call(box.querySelectorAll("[data-tag] input"), function (input) {
      return input.value === value;
    });
    if (same) {
      var chip = same.closest("[data-tag]");
      chip.classList.remove("is-again");
      void chip.offsetWidth;
      chip.classList.add("is-again");
      return;
    }
    var chip = box.querySelector("[data-tags-template]").content.firstElementChild.cloneNode(true);
    chip.querySelector(".nv-tag-text").textContent = value;
    chip.querySelector("input").value = value;
    var label = box.querySelector("[data-tags-input]").dataset.removeLabel || "";
    chip.querySelector("[data-tags-remove]").setAttribute("aria-label", label.replace("{name}", value));
    box.querySelector("[data-tags-list]").appendChild(chip);
  }
  document.addEventListener("keydown", function (event) {
    var input = event.target;
    if (!input.matches || !input.matches("[data-tags-input]")) return;
    var box = input.closest("[data-tags]");
    if (event.key === "Enter" || event.key === ",") {
      event.preventDefault();
      addTag(box, input.value);
      input.value = "";
      input.dispatchEvent(new Event("input", { bubbles: true }));
    } else if (event.key === "Backspace" && input.value === "") {
      var chips = box.querySelectorAll("[data-tag]");
      if (!chips.length) return;
      event.preventDefault();
      input.value = chips[chips.length - 1].querySelector("input").value;
      chips[chips.length - 1].remove();
    }
  });
  // The typing box carries the field's name so that, without the script, it adds one more word.
  // With the script its words are chips, and the box left empty is no word: it isn't sent.
  document.addEventListener("formdata", function (event) {
    event.target.querySelectorAll("[data-tags-input]").forEach(function (input) {
      if (!input.name || input.value.trim() !== "") return;
      var kept = event.formData.getAll(input.name).filter(function (value) {
        return typeof value !== "string" || value.trim() !== "";
      });
      event.formData.delete(input.name);
      kept.forEach(function (value) { event.formData.append(input.name, value); });
    });
  }, true);
  document.addEventListener("paste", function (event) {
    var input = event.target;
    if (!input.matches || !input.matches("[data-tags-input]")) return;
    var text = (event.clipboardData || window.clipboardData).getData("text");
    if (!/[,\n]/.test(text)) return;
    event.preventDefault();
    var box = input.closest("[data-tags]");
    text.split(/[,\n]/).forEach(function (word) { addTag(box, word); });
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });
  document.addEventListener("click", function (event) {
    var remove = event.target.closest && event.target.closest("[data-tags-remove]");
    if (remove) {
      var box = remove.closest("[data-tags]");
      remove.closest("[data-tag]").remove();
      box.querySelector("[data-tags-input]").focus();
      box.dispatchEvent(new Event("input", { bubbles: true }));
      return;
    }
    // A click anywhere in the box is a click in its text box.
    var tags = event.target.closest && event.target.closest("[data-tags]");
    if (tags && event.target === tags) tags.querySelector("[data-tags-input]").focus();
  });

  // Rows: added from the template, removed, moved up and down. Their fields are numbered again
  // after each change, `parts[0][name]` for the first row, so the form sends them in the order
  // shown.
  function renumberRows(box) {
    var name = box.dataset.repeatName;
    var id = box.dataset.repeatId;
    box.querySelectorAll("[data-repeat-list] > [data-repeat-row]").forEach(function (row, index) {
      row.querySelectorAll("[name]").forEach(function (input) {
        input.name = input.name.replace(/^[^\[]+\[[^\]]*\]/, name + "[" + index + "]");
      });
      ["id", "for"].forEach(function (attribute) {
        row.querySelectorAll("[" + attribute + "]").forEach(function (element) {
          var value = element.getAttribute(attribute);
          if (value.indexOf(id + "-") !== 0) return;
          var rest = value.slice(id.length + 1);
          element.setAttribute(attribute, id + "-" + index + rest.slice(rest.indexOf("-")));
        });
      });
    });
  }
  document.addEventListener("click", function (event) {
    var button = event.target.closest && event.target.closest("[data-repeat-add], [data-repeat-remove], [data-repeat-up], [data-repeat-down]");
    if (!button) return;
    var box = button.closest("[data-repeat]");
    var list = box.querySelector("[data-repeat-list]");
    var row = button.closest("[data-repeat-row]");
    if (button.matches("[data-repeat-add]")) {
      row = box.querySelector("[data-repeat-template]").content.firstElementChild.cloneNode(true);
      row.classList.add("is-new");
      list.appendChild(row);
      renumberRows(box);
      var first = row.querySelector("input:not([type=hidden]), select");
      if (first) first.focus();
    } else if (button.matches("[data-repeat-remove]")) {
      var next = row.nextElementSibling || row.previousElementSibling;
      row.remove();
      renumberRows(box);
      var focus = next && next.querySelector("[data-repeat-remove]");
      (focus || box.querySelector("[data-repeat-add]")).focus();
    } else if (button.matches("[data-repeat-up]") && row.previousElementSibling) {
      list.insertBefore(row, row.previousElementSibling);
      renumberRows(box);
      button.focus();
    } else if (button.matches("[data-repeat-down]") && row.nextElementSibling) {
      list.insertBefore(row.nextElementSibling, row);
      renumberRows(box);
      button.focus();
    }
    box.dispatchEvent(new Event("input", { bubbles: true }));
  });

  // Fields shown only while another field holds some value follow that field as it changes.
  // A hidden field's controls are switched off, so the form doesn't send them.
  function sentValue(form, name) {
    var value = "";
    form.querySelectorAll("[name]").forEach(function (control) {
      if (control.name !== name || control.disabled) return;
      if (control.type === "checkbox" || control.type === "radio") {
        if (control.checked) value = control.value;
      } else {
        value = control.value;
      }
    });
    return value;
  }
  // A hidden field holds nothing for a field that waits for it, wherever each stands in the
  // form: followed until nothing changes, as the server reads it.
  function followConditions(form) {
    var rounds = form.querySelectorAll("[data-visible-when]").length;
    while (rounds-- > 0 && followOnce(form));
  }
  function followOnce(form) {
    var changed = false;
    form.querySelectorAll("[data-visible-when]").forEach(function (item) {
      var values = JSON.parse(item.dataset.visibleValues || "[]");
      var shown = values.indexOf(sentValue(form, item.dataset.visibleWhen)) !== -1;
      if (shown && item.hidden) {
        item.classList.remove("is-appearing");
        void item.offsetWidth;
        item.classList.add("is-appearing");
      }
      if (item.hidden === shown) changed = true;
      item.hidden = !shown;
      item.querySelectorAll("input, select, textarea, button").forEach(function (control) {
        if (!shown && !control.disabled) {
          control.disabled = true;
          control.dataset.hiddenOff = "";
        } else if (shown && control.hasAttribute("data-hidden-off")) {
          control.disabled = false;
          delete control.dataset.hiddenOff;
        }
        // A select with search follows its select.
        if (control.tomselect) {
          if (control.disabled) control.tomselect.disable();
          else control.tomselect.enable();
        }
      });
    });
    return changed;
  }
  function followAllConditions() {
    document.querySelectorAll("form").forEach(function (form) {
      if (form.querySelector("[data-visible-when]")) followConditions(form);
    });
  }
  ["input", "change"].forEach(function (type) {
    document.addEventListener(type, function (event) {
      var form = event.target.closest && event.target.closest("form");
      if (form && form.querySelector("[data-visible-when]")) followConditions(form);
    });
  });
  document.addEventListener("htmx:afterSettle", followAllConditions);
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", followAllConditions);
  else followAllConditions();

  // Selects with search: a select marked `data-select-search` gets a list with a search box
  // over it (Tom Select), loaded the first time a page has one. The select stays in the form
  // and holds the value; the list is drawn with the panel's own classes, an enum value's icon
  // from the select's template and its colour as a dot. A morph puts the server's select
  // back, so a list whose select was replaced is set up again.
  // A vendor library, loaded once from the panel's own origin the first time a page needs it;
  // `name` is the global it defines.
  var libraries = {};
  function loadLibrary(src, name) {
    if (window[name]) return Promise.resolve();
    if (!libraries[name]) {
      libraries[name] = new Promise(function (resolve, reject) {
        var script = document.createElement("script");
        script.src = src;
        script.addEventListener("load", resolve);
        script.addEventListener("error", function () { delete libraries[name]; reject(); });
        document.head.appendChild(script);
      });
    }
    return libraries[name];
  }

  function selectIcons(select) {
    var icons = {};
    var template = select.parentElement.querySelector("template[data-select-icons]");
    if (!template) return icons;
    template.content.querySelectorAll("[data-value]").forEach(function (icon) {
      icons[icon.dataset.value] = icon.innerHTML;
    });
    return icons;
  }

  // An option's label with its icon or colour, as HTML: the icons are the server's own SVG.
  function selectLabel(data, escape, icons) {
    var own = Object.prototype.hasOwnProperty.call(icons, data.value) ? icons[data.value] : "";
    var mark = own || (data.color ? '<span class="nv-select-dot" data-color="' + escape(data.color) + '"></span>' : "");
    return mark + '<span class="nv-select-text">' + escape(data.text) + "</span>";
  }

  // The list hangs under its box, fixed to the window so a scrolling dialog or menu doesn't
  // cut it off, or above the box when there is more room there.
  function placeSelectList(ts) {
    var list = ts.dropdown;
    if (!ts.isOpen) return;
    var box = (ts.wrapper.closest(".nv-control") || ts.wrapper).getBoundingClientRect();
    list.style.width = box.width + "px";
    var height = list.offsetHeight;
    var below = window.innerHeight - box.bottom;
    var above = below < height + 12 && box.top > below;
    list.classList.toggle("is-above", above);
    // Placed against the window, unless an ancestor has a transform: measure where 0,0 lands.
    list.style.left = "0px";
    list.style.top = "0px";
    var origin = list.getBoundingClientRect();
    list.style.left = box.left - origin.left + "px";
    list.style.top = (above ? box.top - height - 4 : box.bottom + 4) - origin.top + "px";
  }

  // In a filter's menu the open list stays inside the menu: the filter's form grows by the
  // list's height, so the menu ends under the list rather than in the middle of it.
  function makeRoomInMenu(ts) {
    var body = ts.wrapper.closest(".nv-filter-body");
    if (!body) return;
    var below = ts.isOpen && !ts.dropdown.classList.contains("is-above");
    body.style.paddingBottom = below ? ts.dropdown.offsetHeight + 8 + "px" : "";
  }

  // The selects a list was built over. One a swap took out of the page has its list taken
  // down too, with the listeners it keeps on the page, which would otherwise stay for good.
  var built = [];
  function dropDetached() {
    built = built.filter(function (select) {
      if (select.isConnected) return true;
      if (select.tomselect) select.tomselect.destroy();
      return false;
    });
  }

  function searchSelect(select) {
    var old = select.tomselect;
    if (old && old.wrapper.isConnected && select.classList.contains("tomselected")) return;
    if (old) {
      // A morph put the server's select back: the old list goes with its listeners on the
      // page, and the select keeps the server's options and what is picked, which the
      // library's own undoing would set back to what it first found.
      var options = select.innerHTML;
      var picked = Array.prototype.filter.call(select.options, function (option) { return option.selected; })
        .map(function (option) { return option.value; });
      old.destroy();
      select.innerHTML = options;
      Array.prototype.forEach.call(select.options, function (option) {
        option.selected = picked.indexOf(option.value) !== -1;
      });
    }
    var icons = selectIcons(select);
    var multiple = select.multiple;
    var removeLabel = select.dataset.removeLabel || "";
    // The wrapper would take the select's classes; the box around it is the panel's.
    var classes = select.className;
    select.className = "";
    // A picker of more records than its page lists asks the server for those matching what is
    // typed, a page of `<option>`s at a time; the list asks for the next page as it scrolls to
    // its end, while the server says another follows (`Navis-Pick-Next`).
    var pickUrl = select.dataset.pickUrl;
    var pickPage = function (query, page) {
      return pickUrl + (pickUrl.indexOf("?") === -1 ? "?" : "&") + "search=" + encodeURIComponent(query) +
        (page ? "&page=" + encodeURIComponent(page) : "");
    };
    // The records the server found for each of the words typed, by value.
    var found = {};
    var remote = pickUrl ? {
      plugins: ["virtual_scroll"],
      searchField: [],
      // The records found, not the one picked already, which may not match what is typed.
      hideSelected: true,
      preload: "focus",
      loadThrottle: 300,
      firstUrl: function (query) { return pickPage(query); },
      load: function (query, callback) {
        var self = this;
        panelFetch(select, self.getUrl(query), {})
          .then(function (response) {
            if (!response.ok) return "";
            var next = response.headers.get("Navis-Pick-Next");
            if (next) self.setNextUrl(query, pickPage(query, next));
            return response.text();
          })
          .then(function (html) {
            var page = document.createElement("template");
            page.innerHTML = html;
            var options = Array.prototype.map.call(page.content.querySelectorAll("option"), function (option) {
              return { value: option.value, text: option.textContent, edit: option.dataset.edit };
            });
            found[query] = found[query] || {};
            options.forEach(function (option) { found[query][option.value] = true; });
            callback(options);
          })
          .catch(function () { callback(); });
      },
    } : {};
    // A select of several keeps to a line or two: the first few picked show as chips, the
    // others are counted in a "+N" that shows them all, and its list ticks every option picked,
    // those picked first when it opens (Tom Select's checkbox_options plugin).
    // `0` names no chip and only counts them.
    var chipValues = multiple && select.dataset.chipValues ? parseInt(select.dataset.chipValues, 10) : -1;
    var compact = chipValues >= 0 && window.TomSelect.plugins && window.TomSelect.plugins.checkbox_options ? {
      plugins: (remote.plugins || []).concat([{ name: "checkbox_options", options: { className: "nv-checkbox" } }]),
      hideSelected: false,
      sortField: [{ field: "nv_unpicked" }, { field: "$score", direction: "desc" }, { field: "$order" }],
    } : {};
    // Its list, which keeps the records picked, shows those of them the server found for the
    // words typed, as it does the others.
    if (pickUrl && compact.plugins) {
      compact.score = function (query) {
        return function (item) {
          return !query || (found[query] && found[query][item.value]) ? 1 : 0;
        };
      };
    }
    if (built.indexOf(select) === -1) built.push(select);
    // The field the cursor starts in: the box drawn over it takes the focus on.
    var focused = document.activeElement === select;
    var ts = new window.TomSelect(select, Object.assign({
      maxOptions: null,
      maxItems: multiple ? null : 1,
      // The first line of an optional select clears it, as in the native one.
      allowEmptyOption: !select.required && !multiple,
      hideSelected: multiple,
      closeAfterSelect: !multiple,
      // A pick in a select of several clears the words typed, so the next search starts
      // afresh; the list follows typing at once (its values are all in the page).
      clearAfterSelect: true,
      refreshThrottle: 0,
      placeholder: select.dataset.placeholder || "",
      wrapperClass: "ts-wrapper nv-select",
      dropdownClass: "ts-dropdown nv-select-list",
      render: {
        option: function (data, escape) {
          return '<div class="nv-select-option">' + selectLabel(data, escape, icons) + "</div>";
        },
        item: function (data, escape) {
          var self = this;
          var item = document.createElement("div");
          item.className = multiple ? "nv-tag nv-select-item" : "nv-select-item";
          // The empty line of an optional select is a hint, not a value: in the box it says the
          // box searches, as the box of a select with nothing picked does.
          if (data.value === "") {
            item.classList.add("is-placeholder");
            item.textContent = select.dataset.placeholder || data.text;
            return item;
          }
          item.innerHTML = selectLabel(data, escape, icons);
          if (!multiple) return item;
          // A chip's button takes it back; the keyboard does that with Backspace.
          var remove = document.createElement("button");
          remove.type = "button";
          remove.className = "nv-tag-remove";
          remove.tabIndex = -1;
          remove.setAttribute("aria-label", removeLabel.replace("{name}", function () { return data.text; }));
          remove.innerHTML = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M18 6 6 18"/><path d="m6 6 12 12"/></svg>';
          remove.addEventListener("mousedown", function (event) {
            event.preventDefault();
            event.stopPropagation();
          });
          remove.addEventListener("click", function (event) {
            event.preventDefault();
            event.stopPropagation();
            if (self.isLocked) return;
            self.removeItem(data.value);
            self.refreshOptions(false);
          });
          item.appendChild(remove);
          return item;
        },
        no_results: function (data, escape) {
          return '<div class="no-results">' + escape(select.dataset.noResults || "") + "</div>";
        },
        loading_more: function (data, escape) {
          return '<div class="nv-select-more">' + escape(select.dataset.loadingMore || "") + "</div>";
        },
        // The list simply ends.
        no_more_results: function () { return null; },
      },
    }, remote, compact));
    if (compact.plugins) foldChips(ts, chipValues, select.dataset.moreLabel || "");
    if (focused) focusClosed(ts);
    classes.split(" ").filter(Boolean).forEach(function (name) { select.classList.add(name); });
    ["dropdown_open", "dropdown_close", "blur", "type", "item_add", "item_remove"].forEach(function (event) {
      ts.on(event, function () {
        // What was picked gives way to the words typed.
        ts.wrapper.classList.toggle("has-query", ts.inputValue() !== "");
        placeSelectList(ts);
        makeRoomInMenu(ts);
      });
    });
  }

  // Puts the cursor in the box of `ts` without opening its list, as a native select takes it; a
  // picker that asks the server for its records opens with those it finds.
  function focusClosed(ts) {
    ts.settings.openOnFocus = false;
    ts.focus();
    // Tom Select answers to the focus right after this.
    setTimeout(function () { ts.settings.openOnFocus = true; }, 0);
  }

  // Shows the first `count` chips of `ts` and a "+N" for the others, which shows them all; a
  // list that opens puts the options picked first, and keeps them there until it closes.
  function foldChips(ts, count, moreLabel) {
    var more = document.createElement("button");
    more.type = "button";
    more.className = "nv-tag nv-select-more-chips";
    more.tabIndex = -1;
    more.addEventListener("mousedown", function (event) {
      event.preventDefault();
      event.stopPropagation();
    });
    more.addEventListener("click", function (event) {
      event.preventDefault();
      event.stopPropagation();
      ts.wrapper.classList.add("is-unfolded");
      fold();
    });
    function fold() {
      var chips = ts.control.querySelectorAll(".nv-select-item");
      var unfolded = ts.wrapper.classList.contains("is-unfolded");
      chips.forEach(function (chip, index) {
        chip.classList.toggle("is-folded", !unfolded && index >= count);
      });
      var hidden = unfolded ? 0 : Math.max(0, chips.length - count);
      more.hidden = hidden === 0;
      more.textContent = "+" + hidden;
      more.setAttribute("aria-label", moreLabel.replace("{count}", hidden));
      if (chips.length) chips[chips.length - 1].after(more);
    }
    ts.on("item_add", fold);
    ts.on("item_remove", fold);
    // A page of records asked for redraws the chips of those among them already picked.
    ts.hook("after", "updateOption", fold);
    ts.on("dropdown_open", function () {
      Object.keys(ts.options).forEach(function (value) {
        ts.options[value].nv_unpicked = ts.items.indexOf(value) === -1 ? 1 : 0;
      });
      // Tom Select keeps the last results while the words typed are the same.
      ts.lastQuery = null;
      ts.refreshOptions(false);
    });
    fold();
  }

  // The elements matching `selector` in `root`, `root` itself included.
  function within(root, selector) {
    var found = Array.prototype.slice.call(root.querySelectorAll(selector));
    if (root.matches && root.matches(selector)) found.unshift(root);
    return found;
  }

  // The selects with search in `root` (the whole page by default). One in a folded menu, such
  // as a filter's, waits until the menu opens: building its list measures the page, which a
  // swap elsewhere shouldn't pay for.
  function setUpSelects(root) {
    dropDetached();
    var selects = within(root || document, "select[data-select-search]").filter(function (select) {
      return !select.closest("details:not([open])");
    });
    if (!selects.length) return;
    var paging = selects.filter(function (select) { return select.dataset.pickScript; })[0];
    var checking = selects.filter(function (select) { return select.dataset.checksScript; })[0];
    loadLibrary(selects[0].dataset.script, "TomSelect").then(function () {
      // A picker that pages its records needs Tom Select's plugin for that, loaded after it.
      if (!paging) return;
      return loadLibrary(paging.dataset.pickScript, "virtual_scroll").then(function () {
        if (!window.TomSelect.plugins || !window.TomSelect.plugins.virtual_scroll) {
          window.TomSelect.define("virtual_scroll", window.virtual_scroll);
        }
      });
    }).then(function () {
      // A select of several in a form ticks its options with Tom Select's plugin for that.
      if (!checking) return;
      return loadLibrary(checking.dataset.checksScript, "checkbox_options").then(function () {
        if (!window.TomSelect.plugins || !window.TomSelect.plugins.checkbox_options) {
          window.TomSelect.define("checkbox_options", window.checkbox_options);
        }
      });
    }).then(function () {
      selects.forEach(function (select) {
        if (select.isConnected) searchSelect(select);
      });
    }).catch(function () {});
  }
  document.addEventListener("htmx:afterSettle", function (event) {
    if (!isPageSwap(event)) setUpSelects(event.detail.elt || document);
  });
  document.addEventListener("toggle", function (event) {
    if (event.target.tagName === "DETAILS" && event.target.open) setUpSelects(event.target);
  }, true);
  ["scroll", "resize"].forEach(function (type) {
    window.addEventListener(type, function () {
      document.querySelectorAll("select.tomselected").forEach(function (select) {
        if (select.tomselect) placeSelectList(select.tomselect);
      });
    }, { passive: true, capture: true });
  });

  // Calendars: a date, time or date-time box marked `data-calendar` stays the browser's own box,
  // which takes typing; the button beside it, shown once the library (Vanilla Calendar Pro) is
  // loaded, opens a calendar in a popup that writes the value back as the box takes it and fires
  // `input` and `change`. A filter's range of dates picks both its boxes at once. Month and day
  // names come from the browser's Intl in the page's language, the week starts on the day the
  // server says, and "today" and "now" are the panel's clock.
  var calendar = null;

  // The boxes with a calendar in `root` (the whole page by default) that aren't ready yet.
  function setUpCalendars(root) {
    if (calendar && !calendar.popup.isConnected) closeCalendar(false);
    var inputs = within(root || document, "input[data-calendar]:not([data-calendar-ready])");
    if (!inputs.length) return;
    loadLibrary(inputs[0].dataset.script, "VanillaCalendarPro").then(function () {
      inputs.forEach(function (input) {
        input.setAttribute("data-calendar-ready", "");
        var box = input.closest(".nv-control");
        var button = box && box.querySelector("[data-calendar-open]");
        if (button) button.hidden = false;
        if (input.type === "date" || input.type === "datetime-local") showInPanelFormat(input);
      });
    }).catch(function () {});
  }
  document.addEventListener("htmx:afterSettle", function (event) {
    if (!isPageSwap(event)) setUpCalendars(event.detail.elt || document);
  });

  // A date or date-time box shows and takes the date in the panel's language (31.12.2026 in
  // Ukrainian, 12/31/2026 in American English) rather than the browser's: a text box in its
  // place, labelled as it was, while the browser's own box, out of sight, keeps the value it
  // sends (2026-12-31T14:30) and the calendar writes to.
  function dateParts(lang, withTime, when) {
    var options = { year: "numeric", month: "2-digit", day: "2-digit", timeZone: "UTC" };
    if (withTime) {
      options.hour = "2-digit";
      options.minute = "2-digit";
      options.hour12 = twelveHours(lang);
    }
    return new Intl.DateTimeFormat(lang, options).formatToParts(when);
  }
  function datePattern(lang, withTime) {
    var names = null;
    try {
      names = new Intl.DisplayNames(lang, { type: "dateTimeField" });
    } catch (error) {
      names = null;
    }
    var sample = new Date(Date.UTC(2026, 11, 31, 14, 30));
    var counts = { day: 2, month: 2, year: 4, hour: 2, minute: 2 };
    return dateParts(lang, withTime, sample).map(function (part) {
      if (part.type === "literal" || part.type === "dayPeriod") return part.value;
      // The field's name's first letter, as "dd.mm.yyyy" reads; a script without letter
      // cases shows the sample's digits instead.
      var letter = names ? (names.of(part.type) || "").charAt(0).toLowerCase() : "";
      if (!letter || letter === letter.toUpperCase()) return part.value;
      return letter.repeat(counts[part.type] || 2);
    }).join("");
  }
  function formatDate(lang, withTime, value) {
    var found = /^(\d{4})-(\d{2})-(\d{2})(?:T(\d{2}):(\d{2}))?/.exec(value);
    if (!found) return "";
    var when = new Date(Date.UTC(Number(found[1]), Number(found[2]) - 1, Number(found[3]),
      Number(found[4] || 0), Number(found[5] || 0)));
    return dateParts(lang, withTime, when).map(function (part) { return part.value; }).join("");
  }
  // What was typed, read in the order the language writes a date; "" when it isn't one.
  function parseDate(lang, withTime, text) {
    var numbers = text.match(/\d+/g) || [];
    var order = dateParts(lang, withTime, new Date(Date.UTC(2026, 11, 31, 14, 30))).filter(function (part) {
      return ["day", "month", "year", "hour", "minute"].indexOf(part.type) >= 0;
    });
    if (numbers.length !== order.length) return "";
    var got = {};
    order.forEach(function (part, at) { got[part.type] = Number(numbers[at]); });
    if (withTime && twelveHours(lang)) {
      var evening = dateParts(lang, true, new Date(Date.UTC(2026, 0, 1, 15))).find(function (part) {
        return part.type === "dayPeriod";
      });
      var pm = evening && text.toLowerCase().indexOf(evening.value.toLowerCase()) >= 0;
      if (got.hour === 12) got.hour = 0;
      if (pm) got.hour += 12;
    }
    var check = new Date(Date.UTC(got.year, got.month - 1, got.day));
    if (got.year < 1000 || check.getUTCMonth() !== got.month - 1 || check.getUTCDate() !== got.day) return "";
    var pad = function (number, size) { return String(number).padStart(size, "0"); };
    var day = pad(got.year, 4) + "-" + pad(got.month, 2) + "-" + pad(got.day, 2);
    if (!withTime) return day;
    if (!(got.hour >= 0 && got.hour < 24 && got.minute >= 0 && got.minute < 60)) return "";
    return day + "T" + pad(got.hour, 2) + ":" + pad(got.minute, 2);
  }
  function showInPanelFormat(input) {
    var lang = document.documentElement.lang || "en";
    var withTime = input.type === "datetime-local";
    var shown = document.createElement("input");
    shown.type = "text";
    shown.className = input.className;
    shown.autocomplete = "off";
    shown.inputMode = "numeric";
    shown.placeholder = datePattern(lang, withTime);
    shown.value = formatDate(lang, withTime, input.value);
    shown.disabled = input.disabled;
    shown.readOnly = input.readOnly;
    shown.required = input.required;
    ["aria-describedby", "aria-invalid", "aria-label"].forEach(function (name) {
      if (input.hasAttribute(name)) shown.setAttribute(name, input.getAttribute(name));
    });
    // The label names the box the user types in.
    if (input.id) {
      shown.id = input.id;
      input.id = input.id + "-value";
    }
    input.required = false;
    input.tabIndex = -1;
    input.setAttribute("aria-hidden", "true");
    input.classList.add("nv-visually-hidden");
    input.parentNode.insertBefore(shown, input);
    var name = input.name;
    // A text that isn't a date is sent as typed, so the server says what's wrong with it
    // rather than the field going empty.
    var sendTyped = function (typed) {
      if (typed) {
        shown.name = name;
        input.removeAttribute("name");
      } else {
        shown.removeAttribute("name");
        input.name = name;
      }
    };
    input.addEventListener("change", function () {
      sendTyped(false);
      shown.value = formatDate(lang, withTime, input.value);
    });
    shown.addEventListener("change", function () {
      var typed = shown.value.trim();
      var value = typed ? parseDate(lang, withTime, typed) : "";
      setValue(input, value);
      sendTyped(Boolean(typed && !value));
      if (value) shown.value = formatDate(lang, withTime, value);
    });
  }

  // The panel's date and time now, in its time zone.
  function nowOn(zone) {
    var parts = {};
    try {
      new Intl.DateTimeFormat("en-GB", {
        timeZone: zone || undefined, year: "numeric", month: "2-digit", day: "2-digit",
        hour: "2-digit", minute: "2-digit", hourCycle: "h23",
      }).formatToParts(new Date()).forEach(function (part) { parts[part.type] = part.value; });
    } catch (error) {
      return nowOn(null);
    }
    return { date: parts.year + "-" + parts.month + "-" + parts.day, time: parts.hour + ":" + parts.minute };
  }

  // Whether the language reads the clock in twelve hours.
  function twelveHours(lang) {
    try {
      var cycle = new Intl.DateTimeFormat(lang, { hour: "numeric" }).resolvedOptions().hourCycle;
      return cycle === "h12" || cycle === "h11";
    } catch (error) {
      return false;
    }
  }

  // "15:05" as the calendar's twelve-hour clock writes it, "03:05 PM", and back.
  function toTwelve(time) {
    var hours = Number(time.slice(0, 2));
    var keeping = hours >= 12 ? "PM" : "AM";
    var shown = hours % 12 === 0 ? 12 : hours % 12;
    return String(shown).padStart(2, "0") + ":" + time.slice(3, 5) + " " + keeping;
  }
  function calendarTime(context, twelve) {
    var hours = Number(context.selectedHours);
    if (twelve) {
      if (context.selectedKeeping === "PM" && hours < 12) hours += 12;
      if (context.selectedKeeping === "AM" && hours === 12) hours = 0;
    }
    return String(hours).padStart(2, "0") + ":" + String(context.selectedMinutes).padStart(2, "0");
  }

  // The boxes a calendar fills: one, or a range's two in order.
  function calendarInputs(opener) {
    var input = opener.closest(".nv-control").querySelector("input[data-calendar]");
    var range = input.dataset.calendarRange;
    if (!range) return [input];
    var ends = (input.form || document).querySelectorAll('input[data-calendar-range="' + range + '"]');
    var from = Array.prototype.find.call(ends, function (end) { return end.dataset.calendarEnd === "from"; });
    var to = Array.prototype.find.call(ends, function (end) { return end.dataset.calendarEnd === "to"; });
    return [from || input, to || input];
  }

  function setValue(input, value) {
    if (input.value === value) return;
    input.value = value;
    input.dispatchEvent(new Event("input", { bubbles: true }));
    input.dispatchEvent(new Event("change", { bubbles: true }));
  }

  // The popup hangs under the box whose button opened it, fixed to the window, or above it
  // when there is more room there.
  function placeCalendar() {
    if (!calendar) return;
    var popup = calendar.popup;
    var box = calendar.opener.closest(".nv-control").getBoundingClientRect();
    var width = document.documentElement.clientWidth;
    var below = window.innerHeight - box.bottom;
    var above = below < popup.offsetHeight + 12 && box.top > below;
    var left = Math.max(8, Math.min(box.right - popup.offsetWidth, width - popup.offsetWidth - 8));
    if (box.left + popup.offsetWidth <= width - 8) left = box.left;
    popup.style.left = "0px";
    popup.style.top = "0px";
    var origin = popup.getBoundingClientRect();
    popup.style.left = left - origin.left + "px";
    popup.style.top = (above ? box.top - popup.offsetHeight - 4 : box.bottom + 4) - origin.top + "px";
  }

  function closeCalendar(focusOpener) {
    if (!calendar) return;
    var was = calendar;
    calendar = null;
    was.calendar.destroy();
    was.popup.remove();
    was.opener.setAttribute("aria-expanded", "false");
    if (focusOpener && document.contains(was.opener)) was.opener.focus();
  }

  // The day button to start from: the one picked, else today, else the month's first.
  function focusDay(popup) {
    var day = popup.querySelector("[data-vc-date-selected] [data-vc-date-btn]") ||
      popup.querySelector("[data-vc-date-today] [data-vc-date-btn]") ||
      popup.querySelector("[data-vc-date-month='current'] [data-vc-date-btn]") ||
      popup.querySelector("input, button");
    if (day) day.focus();
  }

  function openCalendar(opener) {
    var inputs = calendarInputs(opener);
    var input = inputs[0];
    var kind = input.dataset.calendarRange ? "range" : input.type;
    var lang = document.documentElement.lang || "en";
    var texts = readJson("nv-calendar-texts") || {};
    var withTime = kind === "time" || kind === "datetime-local";
    var twelve = withTime && twelveHours(lang);
    var now = nowOn(input.dataset.timeZone);
    var day = function (value) { return /^\d{4}-\d{2}-\d{2}/.test(value) ? value.slice(0, 10) : ""; };
    var time = function (value) {
      var found = /(\d{2}:\d{2})/.exec(kind === "time" ? value : value.slice(11));
      return found ? found[1] : "";
    };

    var popup = document.createElement("div");
    popup.className = "nv-calendar";
    popup.setAttribute("role", "dialog");
    popup.setAttribute("aria-label", opener.getAttribute("aria-label") || "");
    var holder = document.createElement("div");
    popup.appendChild(holder);
    var foot = document.createElement("div");
    foot.className = "nv-calendar-foot";
    [[withTime ? texts.now : texts.today, "today"], [texts.clear, "clear"]].forEach(function (button) {
      var element = document.createElement("button");
      element.type = "button";
      element.className = "nv-calendar-button";
      element.textContent = button[0] || "";
      element.dataset.calendarDo = button[1];
      foot.appendChild(element);
    });
    popup.appendChild(foot);
    (input.form || document.body).appendChild(popup);

    var write = function (self) {
      var context = self.context;
      var dates = context.selectedDates.slice().sort();
      if (kind === "range") {
        if (dates.length < 2) return;
        setValue(inputs[0], dates[0]);
        setValue(inputs[1], dates[dates.length - 1]);
        closeCalendar(true);
      } else if (kind === "date") {
        setValue(input, dates[0] || "");
        closeCalendar(true);
      } else if (kind === "time") {
        setValue(input, calendarTime(context, twelve));
      } else {
        setValue(input, dates[0] ? dates[0] + "T" + calendarTime(context, twelve) : "");
      }
    };
    var options = {
      locale: lang,
      firstWeekday: Number(input.dataset.firstDay || 1),
      dateToday: now.date,
      labels: texts,
      selectionDatesMode: kind === "time" ? false : kind === "range" ? "multiple-ranged" : "single",
      selectionTimeMode: withTime ? (twelve ? 12 : 24) : false,
      enableJumpToSelectedDate: true,
      // A click on the day already picked keeps it; "Clear" empties the box.
      enableDateToggle: kind === "range",
      onClickDate: write,
      onChangeTime: function (self) {
        if (kind === "time" || self.context.selectedDates.length) write(self);
      },
    };
    if (kind === "time") options.layouts = { default: "<#ControlTime />" };
    var dates = inputs.map(function (end) { return day(end.value); }).filter(Boolean);
    if (kind === "range" && dates.length === 2) options.selectedDates = [dates[0] + ":" + dates[1]];
    else if (dates.length) options.selectedDates = [dates[0]];
    var shown = dates[0] || now.date;
    options.selectedMonth = Number(shown.slice(5, 7)) - 1;
    options.selectedYear = Number(shown.slice(0, 4));
    if (withTime) {
      var picked = time(input.value) || now.time;
      options.selectedTime = twelve ? toTwelve(picked) : picked;
    }
    var instance = new window.VanillaCalendarPro.Calendar(holder, options);
    instance.init();
    calendar = { popup: popup, calendar: instance, opener: opener, inputs: inputs, kind: kind, now: now, twelve: twelve };
    opener.setAttribute("aria-expanded", "true");
    placeCalendar();
    focusDay(popup);
  }

  document.addEventListener("click", function (event) {
    var opener = event.target.closest && event.target.closest("[data-calendar-open]");
    if (opener) {
      event.preventDefault();
      var again = calendar && calendar.opener === opener;
      closeCalendar(false);
      if (!again) openCalendar(opener);
      return;
    }
    var action = calendar && event.target.closest && event.target.closest("[data-calendar-do]");
    if (action && calendar.popup.contains(action)) {
      var inputs = calendar.inputs;
      if (action.dataset.calendarDo === "clear") {
        inputs.forEach(function (input) { setValue(input, ""); });
      } else if (calendar.kind === "time") {
        setValue(inputs[0], calendar.now.time);
      } else if (calendar.kind === "datetime-local") {
        setValue(inputs[0], calendar.now.date + "T" + calendar.now.time);
      } else {
        inputs.forEach(function (input) { setValue(input, calendar.now.date); });
      }
      closeCalendar(true);
    }
  });
  // A press outside the popup and its button closes it.
  document.addEventListener("pointerdown", function (event) {
    if (!calendar || calendar.popup.contains(event.target) || calendar.opener.contains(event.target)) return;
    closeCalendar(false);
  });
  // The keys: the library's arrows between days, months and years; PageUp and PageDown for the
  // month before and after, Home and End for the month's first and last day, Escape to close.
  document.addEventListener("keydown", function (event) {
    if (!calendar || !calendar.popup.contains(event.target)) return;
    var popup = calendar.popup;
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      closeCalendar(true);
      return;
    }
    if (!event.target.matches("[data-vc-date-btn]")) return;
    var days = function () {
      return Array.prototype.slice.call(popup.querySelectorAll("[data-vc-date-month='current'] [data-vc-date-btn]"));
    };
    if (event.key === "PageUp" || event.key === "PageDown") {
      event.preventDefault();
      var at = days().indexOf(event.target);
      var arrow = popup.querySelector('[data-vc-arrow="' + (event.key === "PageUp" ? "prev" : "next") + '"]');
      if (!arrow) return;
      arrow.click();
      var after = days();
      var target = after[Math.min(Math.max(at, 0), after.length - 1)];
      if (target) target.focus();
    } else if (event.key === "Home" || event.key === "End") {
      event.preventDefault();
      var all = days();
      var edge = event.key === "Home" ? all[0] : all[all.length - 1];
      if (edge) edge.focus();
    }
  }, true);
  // Leaving the popup with the keyboard closes it.
  document.addEventListener("focusout", function (event) {
    if (!calendar || !calendar.popup.contains(event.target)) return;
    var next = event.relatedTarget;
    if (next && !calendar.popup.contains(next) && next !== calendar.opener) closeCalendar(false);
  });
  ["scroll", "resize"].forEach(function (type) {
    window.addEventListener(type, function (event) {
      if (calendar && !calendar.popup.contains(event.target)) placeCalendar();
    }, { passive: true, capture: true });
  });

  // Markdown fields: buttons and keys put marks around the selection or before its lines, Enter
  // goes on with a list, and the preview is drawn by the panel, cleaned, never in the page.
  function typeInto(area, text, selectFrom, selectTo) {
    area.focus();
    // Typed through the browser, so Ctrl+Z takes it back.
    if (!document.execCommand || !document.execCommand("insertText", false, text)) {
      area.setRangeText(text, area.selectionStart, area.selectionEnd, "end");
      area.dispatchEvent(new Event("input", { bubbles: true }));
    }
    if (selectFrom !== undefined) area.setSelectionRange(selectFrom, selectTo);
  }
  function wrapSelection(area, before, after) {
    var start = area.selectionStart;
    var end = area.selectionEnd;
    var value = area.value;
    var selected = value.slice(start, end);
    // Marks already around the selection come off.
    if (value.slice(start - before.length, start) === before && value.slice(end, end + after.length) === after) {
      area.setSelectionRange(start - before.length, end + after.length);
      typeInto(area, selected, start - before.length, start - before.length + selected.length);
      return;
    }
    typeInto(area, before + selected + after, start + before.length, start + before.length + selected.length);
  }
  var lineMarks = {
    "heading-2": { pattern: /^#{1,6} /, mark: function () { return "## "; } },
    "text-quote": { pattern: /^> ?/, mark: function () { return "> "; } },
    "list": { pattern: /^[-*] (?!\[[ xX]\] )/, mark: function () { return "- "; } },
    "list-ordered": { pattern: /^\d+\. /, mark: function (index) { return index + 1 + ". "; } },
    "list-todo": { pattern: /^[-*] \[[ xX]\] /, mark: function () { return "- [ ] "; } },
  };
  function markLines(area, kind) {
    var value = area.value;
    var from = value.lastIndexOf("\n", area.selectionStart - 1) + 1;
    var to = value.indexOf("\n", area.selectionEnd);
    if (to === -1) to = value.length;
    var lines = value.slice(from, to).split("\n");
    var marks = lineMarks[kind];
    var marked = lines.every(function (line) { return marks.pattern.test(line); });
    var text = lines.map(function (line, index) {
      return marked ? line.replace(marks.pattern, "") : marks.mark(index) + line;
    }).join("\n");
    area.setSelectionRange(from, to);
    // The caret goes after the block, ready for the words that follow the mark.
    typeInto(area, text, from + text.length, from + text.length);
  }
  function markdownTool(area, tool) {
    if (tool === "bold") return wrapSelection(area, "**", "**");
    if (tool === "italic") return wrapSelection(area, "_", "_");
    if (tool === "strikethrough") return wrapSelection(area, "~~", "~~");
    if (tool === "code") {
      var selected = area.value.slice(area.selectionStart, area.selectionEnd);
      return selected.indexOf("\n") === -1 ? wrapSelection(area, "`", "`") : wrapSelection(area, "```\n", "\n```");
    }
    if (tool === "link") {
      var start = area.selectionStart;
      var text = area.value.slice(start, area.selectionEnd);
      if (/^https?:\/\/\S+$/.test(text) || !text) {
        // An address chosen, or nothing: the words go in the brackets first.
        typeInto(area, "[](" + (text || "https://") + ")", start + 1, start + 1);
      } else {
        // Words chosen: the address is chosen next, ready to be typed over.
        typeInto(area, "[" + text + "](https://)", start + text.length + 3, start + text.length + 11);
      }
      return;
    }
    if (lineMarks[tool]) markLines(area, tool);
  }
  document.addEventListener("click", function (event) {
    var button = event.target.closest && event.target.closest("[data-markdown-tool]");
    if (!button) return;
    markdownTool(button.closest("[data-markdown]").querySelector("[data-markdown-input]"), button.dataset.markdownTool);
  });
  document.addEventListener("keydown", function (event) {
    var area = event.target;
    if (!area.matches || !area.matches("[data-markdown-input]") || event.isComposing) return;
    var key = event.key.toLowerCase();
    if ((event.ctrlKey || event.metaKey) && !event.altKey && !event.shiftKey) {
      var tool = { b: "bold", i: "italic", k: "link", e: "code" }[key];
      if (tool) {
        event.preventDefault();
        markdownTool(area, tool);
      }
      return;
    }
    if (key !== "enter" || event.shiftKey || event.ctrlKey || event.metaKey || area.selectionStart !== area.selectionEnd) return;
    // Enter in a list item starts the next one; in an empty one, ends the list with a blank
    // line, so what follows isn't read as part of the last item.
    var value = area.value;
    var caret = area.selectionStart;
    var lineStart = value.lastIndexOf("\n", caret - 1) + 1;
    var line = value.slice(lineStart, caret);
    var found = /^(\s*)([-*] \[[ xX]\] |[-*] |(\d+)\. |> )/.exec(line);
    if (!found) return;
    event.preventDefault();
    if (line === found[0]) {
      area.setSelectionRange(lineStart, caret);
      typeInto(area, "\n", lineStart + 1, lineStart + 1);
      return;
    }
    var mark = found[3] ? Number(found[3]) + 1 + ". " : found[2].replace(/\[[xX]\]/, "[ ]");
    typeInto(area, "\n" + found[1] + mark);
  });
  // Three modes: the text, its preview, or both side by side, which the preview follows as
  // the text changes. The reader's last choice of the text or both is kept for the next field.
  var markdownWide = matchMedia("(min-width: 64rem)");
  var markdownLiveLimit = 50000;
  function markdownBeside(box) {
    return markdownWide.matches && !box.closest("dialog");
  }
  function drawMarkdown(box) {
    var output = box.querySelector("[data-markdown-output]");
    var text = box.querySelector("[data-markdown-input]").value;
    if (box.markdownRequest) box.markdownRequest.abort();
    box.markdownRequest = null;
    if (!text.trim()) {
      output.innerHTML = "";
      output.textContent = output.dataset.empty;
      output.classList.add("is-empty");
      output.removeAttribute("aria-busy");
      return;
    }
    // One request at a time: a newer text drops the answer for an older one.
    var request = new AbortController();
    box.markdownRequest = request;
    output.setAttribute("aria-busy", "true");
    panelFetch(box, document.body.dataset.panel + "/markdown", {
      method: "POST",
      headers: {
        "Content-Type": "application/x-www-form-urlencoded",
        "Accept": "text/html",
        "X-CSRF-Token": document.body.dataset.csrf || "",
      },
      body: new URLSearchParams({ text: text }),
      signal: request.signal,
    }).then(function (response) {
      if (!response.ok) throw new Error(String(response.status));
      return response.text();
    }).then(function (html) {
      // The panel cleaned it: no scripts, no handlers, links that open safely.
      output.classList.remove("is-empty");
      output.innerHTML = html;
    }).catch(function (error) {
      if (error.name === "AbortError") return;
      output.textContent = output.dataset.failed;
      output.classList.add("is-empty");
    }).finally(function () {
      if (box.markdownRequest !== request) return;
      box.markdownRequest = null;
      output.removeAttribute("aria-busy");
    });
  }
  function showMarkdownMode(box, mode) {
    if (mode === "side" && !markdownBeside(box)) mode = "write";
    box.dataset.markdownShown = mode;
    box.querySelectorAll("[data-markdown-mode]").forEach(function (button) {
      button.setAttribute("aria-selected", String(button.dataset.markdownMode === mode));
    });
    box.classList.toggle("is-beside", mode === "side");
    box.querySelector("[data-markdown-editor]").hidden = mode === "preview";
    box.querySelector(".nv-markdown-tools").hidden = mode === "preview";
    box.querySelector("[data-markdown-output]").hidden = mode === "write";
    box.querySelector("[data-markdown-note]").hidden = true;
    clearTimeout(box.markdownTimer);
    if (mode === "write") {
      if (box.markdownRequest) box.markdownRequest.abort();
      return;
    }
    var area = box.querySelector("[data-markdown-input]");
    // Shown again beside the preview, the text box measures its height anew.
    if (mode === "side") autosize(area);
    drawMarkdown(box);
  }
  document.addEventListener("click", function (event) {
    var button = event.target.closest && event.target.closest("[data-markdown-mode]");
    if (!button) return;
    var box = button.closest("[data-markdown]");
    var mode = button.dataset.markdownMode;
    if (mode !== "preview") {
      try { localStorage.setItem("nv-markdown-mode", mode); } catch (error) {}
    }
    showMarkdownMode(box, mode);
    if (mode !== "preview") box.querySelector("[data-markdown-input]").focus();
  });
  // Side by side, the preview is drawn again once typing pauses; a very long text waits longer.
  document.addEventListener("input", function (event) {
    var area = event.target;
    if (!area.matches || !area.matches("[data-markdown-input]")) return;
    var box = area.closest("[data-markdown]");
    if (!box || box.dataset.markdownShown !== "side") return;
    var long = area.value.length > markdownLiveLimit;
    box.querySelector("[data-markdown-note]").hidden = !long;
    clearTimeout(box.markdownTimer);
    box.markdownTimer = setTimeout(function () { drawMarkdown(box); }, long ? 2000 : 400);
  });
  function rememberedMarkdownMode() {
    try { return localStorage.getItem("nv-markdown-mode") === "side" ? "side" : "write"; } catch (error) { return "write"; }
  }
  // Narrower than two columns fit, side by side falls back to the text; wide again, it returns.
  markdownWide.addEventListener("change", function () {
    var mode = rememberedMarkdownMode();
    document.querySelectorAll("[data-markdown][data-markdown-shown]").forEach(function (box) {
      var shown = box.dataset.markdownShown;
      if (shown === "side" || (shown === "write" && mode === "side")) showMarkdownMode(box, mode);
    });
  });
  function showMarkdownBars() {
    document.querySelectorAll("[data-markdown-bar][hidden]").forEach(function (bar) {
      var box = bar.closest("[data-markdown]");
      bar.hidden = false;
      // The script draws the preview in the field, so the page of its own isn't needed.
      var page = box.querySelector("[data-markdown-page]");
      if (page) page.hidden = true;
      if (rememberedMarkdownMode() === "side") showMarkdownMode(box, "side");
      else box.dataset.markdownShown = "write";
    });
  }
  document.addEventListener("htmx:afterSettle", showMarkdownBars);
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", showMarkdownBars);
  else showMarkdownBars();

  // A form fetched into the page's overlay opens as a dialog as soon as it arrives (on the
  // swap, not after the page's other settling work, so it shows at once), and goes away once
  // closed, so the next one starts from what the server sends.
  var overlays = ["nv-overlay", "nv-overlay-pick"];
  document.addEventListener("htmx:afterSwap", function () {
    overlays.forEach(function (id) {
      var overlay = document.getElementById(id);
      if (!overlay) return;
      overlay.querySelectorAll("dialog[data-open-on-load]").forEach(function (dialog) {
        if (!dialog.open) openModal(dialog.id);
      });
    });
  });
  document.addEventListener("close", function (event) {
    var dialog = event.target;
    if (dialog.tagName === "DIALOG" && dialog.parentNode && overlays.indexOf(dialog.parentNode.id) !== -1) {
      dialog.remove();
      // Its selects' lists go with it.
      dropDetached();
    }
  }, true);

  // A picker's "New …" button opens the related resource's form in a dialog over this form,
  // which stays as it is; without the script the button sends the form, which keeps its draft.
  document.addEventListener("click", function (event) {
    var button = event.target.closest("[data-pick-create]");
    if (!button || !window.htmx) return;
    event.preventDefault();
    event.stopPropagation();
    window.htmx.ajax("GET", button.dataset.pickCreate, { target: "#nv-overlay-pick", swap: "innerHTML" });
  }, true);
  // Its "Edit …" button opens the picked record's form the same way; it shows while the record
  // picked is one the user may change, which each of the picker's options says (`data-edit`).
  document.addEventListener("click", function (event) {
    var button = event.target.closest("[data-pick-edit]");
    if (!button || !window.htmx || !button.dataset.pickKey) return;
    event.preventDefault();
    event.stopPropagation();
    var url = button.dataset.pickEdit.replace("{key}", encodeURIComponent(button.dataset.pickKey));
    window.htmx.ajax("GET", url, { target: "#nv-overlay-pick", swap: "innerHTML" });
  }, true);
  function pickedKey(select) {
    var value = select.value;
    if (!value) return "";
    if (select.tomselect) {
      var data = select.tomselect.options[value];
      return (data && data.edit) || "";
    }
    var option = select.selectedOptions[0];
    return (option && option.dataset.edit) || "";
  }
  function showPickEdit(select) {
    var control = select.closest(".nv-control");
    var button = control && control.querySelector("[data-pick-edit]");
    if (!button) return;
    var key = pickedKey(select);
    button.hidden = !key;
    if (key) button.dataset.pickKey = key;
    else delete button.dataset.pickKey;
  }
  document.addEventListener("change", function (event) {
    if (event.target.tagName === "SELECT") showPickEdit(event.target);
  });
  // The record created or changed there is picked in the form under it, under its title now,
  // and its dialog closes.
  document.addEventListener("navis:picked", function (event) {
    var picked = event.detail || {};
    var dialog = document.getElementById("nv-pick-dialog");
    if (dialog) closeModal(dialog);
    // The dialog's form, when one is open over the page's: the pick was made for it.
    var form = document.getElementById("nv-dialog-form") || document.getElementById("nv-page-form");
    var select = form && form.querySelector('select[name="' + CSS.escape(picked.field || "") + '"]');
    if (!select) return;
    var data = { value: picked.value, text: picked.title, edit: picked.edit || "" };
    if (select.tomselect) {
      if (select.tomselect.options[picked.value]) select.tomselect.updateOption(picked.value, data);
      else select.tomselect.addOption(data);
      select.tomselect.setValue(picked.value);
    } else {
      var option = Array.prototype.find.call(select.options, function (option) { return option.value === picked.value; });
      if (!option) {
        option = new Option(picked.title, picked.value);
        select.add(option);
      }
      option.textContent = picked.title;
      if (data.edit) option.dataset.edit = data.edit;
      else delete option.dataset.edit;
      select.value = picked.value;
      select.dispatchEvent(new Event("change", { bubbles: true }));
    }
    showPickEdit(select);
  });

  document.addEventListener("navis:open-modal", function (event) {
    if (event.detail && event.detail.id) openModal(event.detail.id);
  });
  document.addEventListener("navis:close-modal", function (event) {
    if (event.detail && event.detail.id) closeModal(document.getElementById(event.detail.id));
  });

  // Confirmation: a click on anything with `data-confirm` (a link, a submit button, an
  // HTMX trigger, a shortcut's click) first asks in the panel's dialog. Caught while
  // capturing, before HTMX or the browser act; "Confirm" clicks it again. The panel's
  // other questions (leaving unsaved changes) use the same dialog: `asking` gives the
  // heading and what to do on "Confirm" before the click.
  var confirmedClick = null;
  var confirmDefaults = null;

  function labelOf(element) {
    var label = element.querySelector(".nv-btn-label, .nv-dd-label, span");
    return (element.getAttribute("aria-label") || (label && label.textContent) || element.textContent || "").trim();
  }

  function askToConfirm(element, asking) {
    var dialog = document.getElementById("nv-confirm");
    if (!dialog) return false;
    // The texts the page rendered, in its language, before any question replaced them.
    if (!confirmDefaults) {
      confirmDefaults = {
        description: dialog.querySelector(".nv-modal-description").textContent,
        confirm: dialog.querySelector("[data-confirm-yes] .nv-btn-label").textContent,
        icon: dialog.querySelector(".nv-icon-tile").innerHTML,
      };
    }
    var defaults = confirmDefaults;
    var color = element.dataset.confirmColor || element.dataset.color || "primary";
    if (color === "gray") color = "primary";
    var question = element.dataset.confirm;
    // A question about the selected rows says how many: its `:count`, in the language's form.
    var bar = element.closest("[data-bulk]");
    var list = bar && bar.closest(".nv-list");
    if (question && list) question = countForm(question, list.querySelectorAll("[data-select-row]:checked").length);
    dialog.querySelector(".nv-modal-heading").textContent = (asking && asking.heading) || question || labelOf(element);
    // A question of its own needs no "Are you sure?" under it: only what it was given to say.
    var description = dialog.querySelector(".nv-modal-description");
    description.textContent = (asking && asking.description) || element.dataset.confirmDescription || (question ? "" : defaults.description);
    description.hidden = description.textContent === "";
    var yes = dialog.querySelector("[data-confirm-yes]");
    yes.querySelector(".nv-btn-label").textContent = (asking && asking.label) || element.dataset.confirmLabel || defaults.confirm;
    yes.dataset.color = color;
    // Only what can't be undone gets the warning sign in the danger colour; anything else shows
    // the icon of what asked, in grey, so a routine question doesn't look like a delete.
    var tile = dialog.querySelector(".nv-icon-tile");
    var own = !(asking && asking.tone) && color !== "danger" && element.querySelector("svg");
    tile.dataset.color = (asking && asking.tone) || (color === "danger" ? "danger" : "gray");
    tile.innerHTML = own ? own.outerHTML : defaults.icon;
    dialog.confirmFor = element;
    dialog.confirmThen = asking && asking.then;
    openModal("nv-confirm", element);
    yes.focus();
    return true;
  }

  document.addEventListener("click", function (event) {
    var yes = event.target.closest && event.target.closest("[data-confirm-yes]");
    if (yes) {
      var dialog = yes.closest("dialog");
      var element = dialog.confirmFor;
      var then = dialog.confirmThen;
      dialog.confirmFor = null;
      dialog.confirmThen = null;
      closeModal(dialog);
      if (element && document.contains(element)) {
        if (then) then();
        // A form sent after its question was answered says so, as the page that asks without
        // the script does; the server asks again only when it doesn't.
        var answered = null;
        if (element.form && element.type === "submit") {
          answered = document.createElement("input");
          answered.type = "hidden";
          answered.name = "_confirmed";
          answered.value = "1";
          element.form.appendChild(answered);
        }
        confirmedClick = element;
        element.click();
        confirmedClick = null;
        if (answered) answered.remove();
      }
      return;
    }
    var asking = event.target.closest && event.target.closest("[data-confirm]");
    if (!asking || asking.disabled || asking.tagName === "DIALOG") return;
    if (confirmedClick === asking) {
      confirmedClick = null;
      return;
    }
    if (askToConfirm(asking)) {
      event.preventDefault();
      event.stopImmediatePropagation();
    }
  }, true);

  // Tabs that show panels in place: a click or the arrow keys move between them.
  function selectTab(tab) {
    var list = tab.closest("[data-tabs]");
    list.querySelectorAll('[role="tab"]').forEach(function (other) {
      var selected = other === tab;
      other.setAttribute("aria-selected", String(selected));
      other.tabIndex = selected ? 0 : -1;
      var panel = other.dataset.tabPanel && document.getElementById(other.dataset.tabPanel);
      if (!panel) return;
      panel.hidden = !selected;
      panel.classList.toggle("is-active", selected);
    });
    // A form's tab sent with the form opens again if the form comes back.
    var kept = list.parentElement && list.parentElement.querySelector(":scope > [data-tab-kept]");
    if (kept && tab.dataset.tabPanel) kept.value = tab.dataset.tabPanel;
  }

  document.addEventListener("click", function (event) {
    var tab = event.target.closest && event.target.closest("[data-tabs] [data-tab-panel]");
    if (!tab) return;
    // A form's tab is a link to its part for a page without this file; here it opens in place.
    if (tab.hasAttribute("data-form-tab")) event.preventDefault();
    // A record's related list as a tab is a link to the page with that tab open; here it opens
    // in place, its list fetched the first time, and the address keeps it for a reload.
    if (tab.hasAttribute("data-related-tab")) {
      if (!window.htmx || event.ctrlKey || event.metaKey || event.shiftKey || event.button !== 0) return;
      event.preventDefault();
      history.replaceState(history.state, "", tab.href);
      var panel = document.getElementById(tab.dataset.tabPanel);
      if (panel && !panel.firstElementChild) {
        var list = "#" + tab.id.replace(/-tab$/, "");
        window.htmx.ajax("GET", tab.dataset.relatedTab, { target: panel, swap: "innerHTML", select: list });
      }
    }
    selectTab(tab);
  });

  // A record attached, created or deleted in a related list brings back the record's page, of
  // which only the list is swapped in: the counts of the tabs and the cards on that page are
  // taken over too, so they say what the record holds without a reload.
  document.addEventListener("htmx:beforeSwap", function (event) {
    var text = event.detail.xhr && event.detail.xhr.responseText;
    if (!text || (text.indexOf("data-related-count") === -1 && text.indexOf("data-related-cards") === -1)) return;
    var counts = document.querySelectorAll("[data-related-count]");
    var cards = document.querySelector("[data-related-cards]");
    var target = event.detail.target;
    // Only a swap below the cards: one of them is the swap's own target otherwise.
    if (cards && target && (cards === target || cards.contains(target) || target.contains(cards))) cards = null;
    if (!counts.length && !cards) return;
    var page = new DOMParser().parseFromString(text, "text/html");
    counts.forEach(function (count) {
      var fresh = page.getElementById(count.id);
      if (fresh && fresh.hasAttribute("data-related-count")) count.textContent = fresh.textContent;
    });
    var freshCards = cards && page.getElementById(cards.id);
    if (freshCards && freshCards.hasAttribute("data-related-cards")) {
      var taken = document.importNode(freshCards, true);
      cards.replaceWith(taken);
      if (window.htmx) window.htmx.process(taken);
    }
  });

  document.addEventListener("keydown", function (event) {
    var tab = event.target.closest && event.target.closest('[data-tabs] [role="tab"]');
    if (!tab) return;
    var list = tab.closest("[data-tabs]");
    var vertical = list.getAttribute("aria-orientation") === "vertical";
    var keys = vertical ? ["ArrowUp", "ArrowDown"] : ["ArrowLeft", "ArrowRight"];
    var tabs = Array.prototype.slice.call(list.querySelectorAll('[role="tab"]'));
    var index = tabs.indexOf(tab);
    var next = null;
    if (event.key === keys[1]) next = tabs[(index + 1) % tabs.length];
    else if (event.key === keys[0]) next = tabs[(index - 1 + tabs.length) % tabs.length];
    else if (event.key === "Home") next = tabs[0];
    else if (event.key === "End") next = tabs[tabs.length - 1];
    if (!next) return;
    event.preventDefault();
    next.focus();
    if (next.dataset.tabPanel) selectTab(next);
  });

  // A form's steps: one shows at a time, the one the server marked. "Next" sends the form
  // without its files as a Precognition request (`Precognition: true`, the fields of the steps
  // so far in `Precognition-Validate-Only`): the server checks them without saving. Nothing
  // wrong is a 204 and the next step opens; else its answer, the form with what is wrong,
  // gives the error lines, which are copied in place. Only the lines: what was typed,
  // passwords and chosen files stay as they are.
  function stepsOf(steps) {
    return Array.prototype.filter.call(steps.children, function (child) { return child.classList.contains("nv-form-step"); });
  }

  function currentStep(steps) {
    var index = stepsOf(steps).findIndex(function (step) { return step.classList.contains("is-active"); });
    return Math.max(index, 0);
  }

  function showStep(steps, index) {
    stepsOf(steps).forEach(function (step, at) { step.classList.toggle("is-active", at === index); });
    var bar = steps.querySelector(":scope > .nv-form-stepbar");
    if (bar) {
      Array.prototype.forEach.call(bar.children, function (item, at) {
        item.classList.toggle("is-reached", at < index);
        item.classList.toggle("is-travelled", at < index - 1);
        if (at === index) item.setAttribute("aria-current", "step");
        else item.removeAttribute("aria-current");
      });
    }
    if (steps.getBoundingClientRect().top < 0) steps.scrollIntoView({ block: "start" });
  }

  // Whether `element` is in one of the steps up to `index`, or outside the steps.
  function checkedBy(element, index) {
    var step = element.closest(".nv-form-step");
    return !step || stepsOf(step.parentElement).indexOf(step) <= index;
  }

  function clearErrors(form, index) {
    form.querySelectorAll(".nv-field-error").forEach(function (line) {
      if (checkedBy(line, index)) line.remove();
    });
    form.querySelectorAll(".nv-field.is-invalid, .nv-control.is-invalid, [aria-invalid]").forEach(function (element) {
      if (!checkedBy(element, index)) return;
      element.classList.remove("is-invalid");
      element.removeAttribute("aria-invalid");
    });
  }

  // The error lines of `html`, the form sent back, put under the same fields here. Whether
  // there were any.
  function copyErrors(form, html, index) {
    var sent = new DOMParser().parseFromString(html, "text/html");
    var found = false;
    sent.querySelectorAll(".nv-field-error[id]").forEach(function (line) {
      var id = line.id.replace(/-error$/, "");
      var control = form.querySelector("#" + CSS.escape(id)) || form.querySelector("#" + CSS.escape(id + "-label"));
      var field = control && control.closest(".nv-field");
      if (!field || !checkedBy(field, index)) return;
      field.classList.add("is-invalid");
      var box = control.closest(".nv-control");
      if (box) box.classList.add("is-invalid");
      if (control.matches("input, select, textarea")) control.setAttribute("aria-invalid", "true");
      (control.closest(".nv-field-control") || field).appendChild(document.importNode(line, true));
      found = true;
    });
    return found;
  }

  function checkStep(steps) {
    var form = steps.closest("form");
    var index = currentStep(steps);
    if (!form || index >= stepsOf(steps).length - 1 || steps.hasAttribute("data-checking")) return;
    // A file goes only with the whole form.
    var sent = new URLSearchParams();
    new FormData(form).forEach(function (value, key) {
      if (typeof value === "string") sent.append(key, value);
    });
    var only = [];
    Array.prototype.forEach.call(form.elements, function (control) {
      var name = control.name && control.name.split("[")[0];
      if (name && name.charAt(0) !== "_" && checkedBy(control, index) && only.indexOf(name) === -1) only.push(name);
    });
    var headers = { "Precognition": "true", "Precognition-Validate-Only": only.join(",") };
    if (form.id) headers["HX-Target"] = form.id;
    steps.setAttribute("data-checking", "");
    panelFetch(form, form.getAttribute("action"), { method: "POST", body: sent, headers: headers })
      .then(function (response) {
        if (response.status === 204) {
          clearErrors(form, index);
          showStep(steps, index + 1);
          return;
        }
        return response.text().then(function (html) {
          clearErrors(form, index);
          if (!copyErrors(form, html, index)) {
            // Nothing to show under a field: the whole form goes, and the server says why.
            form.requestSubmit();
            return;
          }
          var failed = stepsOf(steps).findIndex(function (step) { return step.querySelector(".nv-field-error"); });
          showStep(steps, failed >= 0 && failed <= index ? failed : index);
          var first = form.querySelector(".nv-form-step.is-active .nv-field.is-invalid input:not([type=hidden]), .nv-form-step.is-active .nv-field.is-invalid select, .nv-form-step.is-active .nv-field.is-invalid textarea");
          if (first) first.focus();
        });
      })
      .finally(function () { steps.removeAttribute("data-checking"); });
  }

  // A part of a form holding `element` opens: its step, its tab, its folded section.
  function revealInForm(element) {
    var step = element.closest(".nv-form-step");
    if (step) showStep(step.parentElement, stepsOf(step.parentElement).indexOf(step));
    var part = element.closest(".nv-form-part");
    var tab = part && document.getElementById(part.id + "-tab");
    if (tab) selectTab(tab);
    var folded = element.closest("details:not([open])");
    if (folded) folded.open = true;
  }

  document.addEventListener("click", function (event) {
    if (!event.target.closest) return;
    var next = event.target.closest("[data-step-next]");
    if (next) {
      event.preventDefault();
      checkStep(next.closest("[data-form-steps]"));
      return;
    }
    var back = event.target.closest("[data-step-back]");
    if (back) {
      event.preventDefault();
      var steps = back.closest("[data-form-steps]");
      showStep(steps, Math.max(currentStep(steps) - 1, 0));
      return;
    }
    // Back to a finished step from the bar; forward only through "Next".
    var reached = event.target.closest(".nv-form-stepbar > .nv-step.is-reached");
    if (reached) {
      showStep(reached.closest("[data-form-steps]"), Array.prototype.indexOf.call(reached.parentElement.children, reached));
      return;
    }
    // A field named in the list of what is wrong, in a part not shown.
    var link = event.target.closest('.nv-error-summary a[href^="#"]');
    var target = link && document.getElementById(link.getAttribute("href").slice(1));
    if (target) revealInForm(target);
  });

  // Enter in a step before the last is "Next", not the form's send. A field's action sends the
  // form to its own address, as always.
  document.addEventListener("submit", function (event) {
    var steps = event.target.querySelector && event.target.querySelector("[data-form-steps]");
    if (!steps || (event.submitter && event.submitter.hasAttribute("formaction"))) return;
    if (currentStep(steps) >= stepsOf(steps).length - 1) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    checkStep(steps);
  }, true);

  // One-time codes: a digit per box, the focus moves on and back, a paste fills every
  // box, and the hidden field carries the whole code.
  function otpBoxes(box) {
    return Array.prototype.slice.call(box.closest("[data-otp]").querySelectorAll("[data-otp-box]"));
  }

  function otpSync(group) {
    var code = Array.prototype.map.call(group.querySelectorAll("[data-otp-box]"), function (box) { return box.value; }).join("");
    group.querySelector("[data-otp-value]").value = code;
  }

  document.addEventListener("input", function (event) {
    var box = event.target.closest && event.target.closest("[data-otp-box]");
    if (!box) return;
    box.value = box.value.replace(/\D/g, "").slice(-1);
    var boxes = otpBoxes(box);
    if (box.value && boxes.indexOf(box) < boxes.length - 1) boxes[boxes.indexOf(box) + 1].focus();
    otpSync(box.closest("[data-otp]"));
  });

  document.addEventListener("keydown", function (event) {
    var box = event.target.closest && event.target.closest("[data-otp-box]");
    if (!box) return;
    var boxes = otpBoxes(box);
    var index = boxes.indexOf(box);
    if (event.key === "Backspace" && !box.value && index > 0) {
      event.preventDefault();
      boxes[index - 1].value = "";
      boxes[index - 1].focus();
      otpSync(box.closest("[data-otp]"));
    } else if (event.key === "ArrowLeft" && index > 0) {
      boxes[index - 1].focus();
    } else if (event.key === "ArrowRight" && index < boxes.length - 1) {
      boxes[index + 1].focus();
    }
  });

  document.addEventListener("paste", function (event) {
    var box = event.target.closest && event.target.closest("[data-otp-box]");
    if (!box) return;
    var digits = (event.clipboardData.getData("text") || "").replace(/\D/g, "");
    if (!digits) return;
    event.preventDefault();
    var boxes = otpBoxes(box);
    boxes.forEach(function (each, index) { each.value = digits.charAt(index) || ""; });
    boxes[Math.min(digits.length, boxes.length) - 1].focus();
    otpSync(box.closest("[data-otp]"));
  });

  // The eye button beside a password shows it as text and back.
  document.addEventListener("click", function (event) {
    var toggle = event.target.closest && event.target.closest("[data-password-toggle]");
    if (!toggle) return;
    var field = document.getElementById(toggle.getAttribute("aria-controls"));
    if (!field) return;
    var shown = field.type === "password";
    field.type = shown ? "text" : "password";
    toggle.setAttribute("aria-pressed", String(shown));
  });

  // Text areas that grow with what is typed.
  function autosize(area) {
    // Hidden, as in a dialog not open yet, it measures nothing; its rows stand until it shows.
    if (!area.getClientRects().length) return;
    area.style.height = "auto";
    area.style.height = area.scrollHeight + "px";
  }
  document.addEventListener("input", function (event) {
    if (event.target.matches && event.target.matches("textarea[data-autosize]")) autosize(event.target);
  });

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

  // Key hints: "mod" is ⌘ on a Mac and Ctrl elsewhere.
  var mac = /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent);
  function showKeyHints(scope) {
    scope.querySelectorAll("[data-kbd]").forEach(function (hint) {
      hint.textContent = hint.dataset.kbd
        .split("+")
        .map(function (key) {
          if (key === "mod") return mac ? "⌘" : "Ctrl";
          if (key === "shift") return mac ? "⇧" : "Shift";
          if (key === "alt") return mac ? "⌥" : "Alt";
          return key.length === 1 ? key.toUpperCase() : key;
        })
        .join(mac ? "" : "+");
    });
  }

  // What a new page needs, after a full load or an SPA link.
  function pageReady() {
    syncSidebar();
    setUpDropdowns(document);
    showKeyHints(document);
    document.querySelectorAll("textarea[data-autosize]").forEach(autosize);
    document.querySelectorAll("dialog[data-open-on-load]").forEach(function (dialog) {
      openModal(dialog.id);
    });
    applyTheme();
    showDensity();
    restoreFolds(document);
    applyAllColumns();
    setUpSelects();
    setUpCalendars();
    (readJson("nv-flashed-notifications") || []).forEach(notify);
    (readJson("nv-sent-notifications") || []).forEach(notify);
  }

  pageReady();
  restoreSidebarScroll();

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
  // A swap of the whole page, which `pageReady` sets up; the other settling work leaves it to it,
  // so each part of a new page is set up once.
  function isPageSwap(event) {
    return event.detail.target === document.body;
  }
  document.addEventListener("htmx:afterSettle", function (event) {
    if (isPageSwap(event)) {
      openDrawer(false);
      hideTooltip();
      pageReady();
      reopenMenus();
    }
  });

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
  window.addEventListener("resize", watchCuts);
  document.addEventListener("htmx:afterSettle", watchCuts);
  watchCuts();

  window.Navis = {
    notify: notify,
    openModal: function (id) { openModal(id); },
    closeModal: function (id) { closeModal(document.getElementById(id)); },
  };
});

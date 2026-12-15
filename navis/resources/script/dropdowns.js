// Drop-down menus.
NavisParts.push(function dropdowns(nv) {
  "use strict";

  // For the other files.
  nv.dropdownOf = dropdownOf;
  nv.placeDropdown = placeDropdown;
  nv.openDropdown = openDropdown;
  nv.closeDropdown = closeDropdown;
  nv.setUpDropdowns = setUpDropdowns;
  nv.reopenMenus = reopenMenus;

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
    nv.hideTooltip();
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
        nv.showFilterPane(parent, null);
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
      // An item the user may not press now stays there with its reason.
      if (open !== dropdown || event.target.closest('[role="menuitem"]:not([data-refused])')) closeDropdown(open, false);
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
  document.addEventListener("htmx:beforeSwap", function (event) {
    // A live block waits for its own menus (live.js) and leaves those beside it as they are.
    if (nv.isLive(event.detail.target)) return;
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
    if (nv.isPageSwap(event)) return;
    setUpDropdowns(event.detail.elt || document);
    nv.showKeyHints(event.detail.elt || document);
    if (!nv.isLive(event.detail.target)) reopenMenus();
  });
  function reopenMenus() {
    openBeforeSwap.forEach(function (open) {
      // A filter set from the menu stays in the menu, on its form, though it now has a chip.
      var dropdown = document.getElementById(open.id);
      if (!dropdown) return;
      openDropdown(dropdown, false);
      if (open.pane) nv.showFilterPane(dropdown, open.pane);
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

  window.addEventListener("scroll", function () {
    document.querySelectorAll("[data-dropdown].is-open").forEach(placeDropdown);
  }, { passive: true, capture: true });
});

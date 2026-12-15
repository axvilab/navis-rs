// The filter menu, the filters' forms, and the filters of a page of the application's own.
NavisParts.push(function filters(nv) {
  "use strict";

  // For the other files.
  nv.showFilterPane = showFilterPane;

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
    nv.placeDropdown(dropdown);
  }

  document.addEventListener("click", function (event) {
    var open = event.target.closest && event.target.closest("[data-filter-open]");
    var back = event.target.closest && event.target.closest("[data-filter-back]");
    if (!open && !back) return;
    // A filter's `<summary>` folds out its form without the script; here the form takes the
    // list's place.
    event.preventDefault();
    var dropdown = nv.dropdownOf(event.target);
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
      nv.closeDropdown(dropdown, false);
      nv.openDropdown(chip, false);
      var first = chip.querySelector("[data-dropdown-panel] input:not([type=hidden])");
      if (first) first.focus();
      return;
    }
    showFilterPane(dropdown, name);
    var field = dropdown.querySelector('[data-filter-pane="' + name + '"] input:not([type=hidden])');
    if (field) field.focus();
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

  // A page's own filters (`data-page-filters`) bring the page again, morphed in place. What the
  // user has there stays: the focus, with the list or the calendar built over a filter; a form with
  // changes not saved; and a lazy block already fetched, whose old figures wait, dimmed, for the new
  // ones rather than fold up under the reader.
  var filtering = null;
  function filtersOf(event) {
    var source = event.detail.requestConfig && event.detail.requestConfig.elt;
    return source && source.closest ? source.closest("[data-page-filters]") : null;
  }
  document.addEventListener("htmx:beforeSwap", function (event) {
    filtering = filtersOf(event);
    // Changed again since it was sent: the next request is about to go, with that change.
    if (filtering && filtering.filtersChanged) event.detail.shouldSwap = false;
  });
  document.addEventListener("change", function (event) {
    var form = event.target.closest && event.target.closest("[data-page-filters]");
    if (form) form.filtersChanged = true;
  });
  document.addEventListener("htmx:configRequest", function (event) {
    if (event.detail.elt.matches("[data-page-filters]")) event.detail.elt.filtersChanged = false;
  });

  // What the controls in `item` would send, as text.
  function valuesIn(item) {
    return Array.prototype.filter.call(item.querySelectorAll("input[name], select[name], textarea[name]"), function (control) {
      return control.checked || !/^(radio|checkbox)$/.test(control.type);
    }).map(function (control) {
      var values = control.selectedOptions
        ? Array.prototype.map.call(control.selectedOptions, function (option) { return option.value; })
        : [control.value];
      return control.name + "=" + JSON.stringify(values);
    }).join("&");
  }

  if (window.Idiomorph) {
    window.Idiomorph.defaults.callbacks.beforeNodeMorphed = function (old, next) {
      if (old.nodeType !== 1 || next.nodeType !== 1) return true;
      if (isFetchedLazy(old, next)) {
        var moved = old.getAttribute("hx-get") !== next.getAttribute("hx-get");
        if (!filtering) {
          // The same page again, as after an action: what the block shows may have changed.
          if (moved) return true;
          old.liveOwed = true;
        } else if (moved) {
          Array.prototype.forEach.call(next.attributes, function (attribute) {
            old.setAttribute(attribute.name, attribute.value);
          });
        } else {
          return false;
        }
        old.setAttribute("data-stale", "");
        return false;
      }
      if (!filtering) return true;
      if (old.matches("[data-page-filters] .nv-form-item") && valuesIn(old) === valuesIn(next)) return false;
      if (old.matches("form[data-unsaved-alert]") && nv.hasChanges(old)) {
        old.action = next.action;
        old.unsavedKept = true;
        return false;
      }
      return true;
    };
  }

  // A lazy block that has come, on a page where it would wait again.
  function isFetchedLazy(old, next) {
    return nv.isLive(old) && next.querySelector(":scope > .nv-live-wait") && !old.querySelector(":scope > .nv-live-wait");
  }

  // "Reset" is gone with what it reset: the first filter takes the focus.
  document.addEventListener("htmx:afterSettle", function (event) {
    var sent = event.detail.requestConfig;
    if (!filtering || !sent || sent.elt === filtering) return;
    var form = document.getElementById(filtering.id);
    if (!form || form.contains(document.activeElement)) return;
    var first = form.querySelector("input:checked, input:not([type=hidden]):not([type=radio]), select, textarea");
    if (first) first.focus({ preventScroll: true });
  });

  // Back to the filters before brings the same page again: it stays where it is scrolled to. The
  // browser would look for the place by what stood there, which a lazy block no longer does.
  var left = null;
  window.addEventListener("popstate", function () {
    var form = document.querySelector("[data-page-filters]");
    left = form && { page: form.getAttribute("action"), top: window.scrollY };
  }, true);
  document.addEventListener("htmx:historyRestore", function () {
    var form = document.querySelector("[data-page-filters]");
    if (left && form && form.getAttribute("action") === left.page) window.scrollTo(0, left.top);
    left = null;
  });
});

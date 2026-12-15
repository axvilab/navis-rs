// The filter menu and the filters' forms.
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
});

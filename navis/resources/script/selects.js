// Selects with search, and the pickers of related records built on them.
NavisParts.push(function selects(nv) {
  "use strict";

  // For the other files.
  nv.dropDetached = dropDetached;
  nv.focusClosed = focusClosed;
  nv.setUpSelects = setUpSelects;

  // Selects with search: a select marked `data-select-search` gets a list with a search box
  // over it (Tom Select), loaded the first time a page has one. The select stays in the form
  // and holds the value; the list is drawn with the panel's own classes, an enum value's icon
  // from the select's template and its colour as a dot. A morph puts the server's select
  // back, so a list whose select was replaced is set up again.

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
      // The line that clears an optional one isn't among what was searched for.
      score: function (query) {
        return function (item) { return query && item.value === "" ? 0 : 1; };
      },
      preload: "focus",
      loadThrottle: 300,
      firstUrl: function (query) { return pickPage(query); },
      load: function (query, callback) {
        var self = this;
        // The first page, asked for as the box takes the focus, may come after the words typed
        // at once and take their turn: they are asked for instead.
        if (query !== self.lastValue) {
          callback();
          self.load(self.lastValue);
          return;
        }
        nv.panelFetch(select, self.getUrl(query), {})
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
    // Left with Escape, the list stays closed until the user turns to it again: the library opens it
    // when an answer comes, and a moment after an option is picked.
    var open = ts.open;
    var leftClosed = false;
    ts.open = function () { if (!leftClosed) open.call(ts); };
    ts.wrapper.addEventListener("keydown", function (event) { leftClosed = event.key === "Escape"; }, true);
    ts.wrapper.addEventListener("mousedown", function () { leftClosed = false; }, true);
    ts.on("blur", function () { leftClosed = false; });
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

  // A plugin of Tom Select, loaded after it.
  function loadPlugin(src, name) {
    return nv.loadLibrary(src, name).then(function () {
      if (!window.TomSelect.plugins || !window.TomSelect.plugins[name]) window.TomSelect.define(name, window[name]);
    });
  }

  // The selects with search in `root` (the whole page by default). One in a folded menu, such
  // as a filter's, waits until the menu opens: building its list measures the page, which a
  // swap elsewhere shouldn't pay for.
  function setUpSelects(root) {
    dropDetached();
    var selects = nv.within(root || document, "select[data-select-search]").filter(function (select) {
      return !select.closest("details:not([open])");
    });
    if (!selects.length) return;
    var paging = selects.filter(function (select) { return select.dataset.pickScript; })[0];
    var checking = selects.filter(function (select) { return select.dataset.checksScript; })[0];
    nv.loadLibrary(selects[0].dataset.script, "TomSelect").then(function () {
      // A picker that pages its records needs Tom Select's plugin for that, loaded after it.
      if (paging) return loadPlugin(paging.dataset.pickScript, "virtual_scroll");
    }).then(function () {
      // A select of several in a form ticks its options with Tom Select's plugin for that.
      if (checking) return loadPlugin(checking.dataset.checksScript, "checkbox_options");
    }).then(function () {
      selects.forEach(function (select) {
        if (select.isConnected) searchSelect(select);
      });
    }).catch(function () {});
  }
  document.addEventListener("htmx:afterSettle", function (event) {
    if (!nv.isPageSwap(event)) setUpSelects(event.detail.elt || document);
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
    if (event.detail.elt) nv.within(event.detail.elt, "form[data-attach]").forEach(settleAttach);
  });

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
    if (dialog) nv.closeModal(dialog);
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
});

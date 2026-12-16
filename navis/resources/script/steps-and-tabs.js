// Tabs and a form's steps.
NavisParts.push(function stepsAndTabs(nv) {
  "use strict";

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

  // The tabs over a list are links, more than a phone has room for at once: the open one is
  // brought into sight, with a part of the next.
  function showOpenTabs(within) {
    within.querySelectorAll(".nv-list-tabs").forEach(function (row) {
      var open = row.querySelector("[aria-current]");
      if (!open) return;
      var room = row.getBoundingClientRect();
      var tab = open.getBoundingClientRect();
      if (tab.left < room.left) row.scrollLeft += tab.left - room.left - 32;
      else if (tab.right > room.right) row.scrollLeft += tab.right - room.right + 32;
    });
  }

  showOpenTabs(document);
  document.addEventListener("htmx:afterSettle", function (event) {
    if (event.detail.elt) showOpenTabs(event.detail.elt);
    // The tab pressed has the focus again, which the swap of its list took.
    var pressed = event.detail.requestConfig && event.detail.requestConfig.elt;
    if (pressed && pressed.matches(".nv-list-tabs .nv-tab") && document.activeElement === document.body) {
      pressed.focus({ preventScroll: true });
    }
  });

  // A form's steps: one shows at a time, the one the server marked. "Next" sends the form
  // without its files as a Precognition request (`Precognition: true`, the fields of the steps
  // so far in `Precognition-Validate-Only`): the server checks them without saving. Nothing
  // wrong is a 204 and the next step opens; else a 422 says what is wrong by field, which is
  // put under the fields here. What was typed, passwords and chosen files stay as they are.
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
    form.querySelectorAll(".nv-field.is-invalid, .nv-row.is-invalid, .nv-row-cell.is-invalid, .nv-tag.is-invalid, .nv-control.is-invalid, [aria-invalid]").forEach(function (element) {
      if (!checkedBy(element, index)) return;
      element.classList.remove("is-invalid");
      element.removeAttribute("aria-invalid");
    });
  }

  // The control of `form` an error is about: of `lines.0.qty` the one named `lines[0][qty]`; else
  // one of the field's, as of a list as a whole.
  function controlOf(form, key) {
    var parts = key.split(".");
    var name = parts[0] + parts.slice(1).map(function (part) { return "[" + part + "]"; }).join("");
    var controls = Array.prototype.filter.call(form.elements, function (control) { return control.type !== "hidden"; });
    return controls.find(function (control) { return control.name === name; }) ||
      controls.find(function (control) { return control.name && control.name.split("[")[0] === parts[0]; }) ||
      // A morph-to's record is chosen once its kind is.
      form.querySelector('[data-morph="' + CSS.escape(parts[0]) + '"] select');
  }

  // Puts `message` under what the error `key` is about. Whether there was a place for it.
  function showError(steps, key, message) {
    var form = steps.closest("form");
    var parts = key.split(".");
    var rows = form.querySelector('[data-repeat-name="' + CSS.escape(parts[0]) + '"]');
    var control = controlOf(form, key);
    var field = (rows || control) && (rows || control).closest(".nv-field");
    if (!field || !checkedBy(field, currentStep(steps))) return false;
    // In a row, under its own field there, or under the row.
    var row = rows && parts.length > 1 && rows.querySelectorAll("[data-repeat-list] > [data-repeat-row]")[parts[1]];
    var cell = row && parts.length > 2 && control && control.closest(".nv-row-cell");
    if (rows && !cell) control = null;
    var tag = field.querySelector("[data-tags]") && parts.length > 1 && field.querySelectorAll("[data-tags-list] > [data-tag]")[parts[1]];
    if (tag) {
      tag.classList.add("is-invalid");
      message = "«" + tag.querySelector(".nv-tag-text").textContent + "»: " + message;
    }
    field.classList.add("is-invalid");
    if (cell || row) (cell || row).classList.add("is-invalid");
    var line = document.importNode(steps.querySelector(":scope > template[data-step-error]").content.firstElementChild, true);
    line.querySelector("span").textContent = message;
    if (control) {
      var box = control.closest(".nv-control");
      if (box) box.classList.add("is-invalid");
      control.setAttribute("aria-invalid", "true");
      if (control.id) line.id = control.id + "-error";
    }
    (cell || row || field.querySelector(":scope > .nv-field-control") || field).appendChild(line);
    return true;
  }

  function checkStep(steps) {
    var form = steps.closest("form");
    var index = currentStep(steps);
    if (!form || index >= stepsOf(steps).length - 1 || steps.hasAttribute("data-checking")) return;
    nv.dropBlankRows(form);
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
    steps.setAttribute("data-checking", "");
    nv.panelFetch(form, form.getAttribute("action"), { method: "POST", body: sent, headers: headers })
      .then(function (response) {
        if (response.status === 204) {
          clearErrors(form, index);
          showStep(steps, index + 1);
          return;
        }
        return (response.status === 422 ? response.json() : Promise.resolve({})).then(function (said) {
          clearErrors(form, index);
          var errors = said.errors || {};
          var shown = Object.keys(errors).filter(function (key) { return showError(steps, key, errors[key][0]); });
          if (!shown.length) {
            // Nothing to show under a field: the whole form goes, and the server says why.
            form.requestSubmit();
            return;
          }
          var failed = stepsOf(steps).findIndex(function (step) { return step.querySelector(".nv-field-error"); });
          showStep(steps, failed >= 0 && failed <= index ? failed : index);
          var first = form.querySelector(".nv-form-step.is-active .nv-row-cell [aria-invalid]") || form.querySelector(".nv-form-step.is-active .nv-field.is-invalid input:not([type=hidden]), .nv-form-step.is-active .nv-field.is-invalid select, .nv-form-step.is-active .nv-field.is-invalid textarea");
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
    // It wasn't sent, so the last step can be.
    nv.formSent(event.target);
    checkStep(steps);
  }, true);
});

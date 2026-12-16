// A form's fields checked before it is sent: by "Next" of its steps, and in a form that says so
// (`data-precognitive`) as they are filled in.
NavisParts.push(function precognition(nv) {
  "use strict";

  nv.checkFields = checkFields;
  nv.dropChecks = dropChecks;
  nv.showFieldError = showFieldError;
  nv.clearFieldError = clearFieldError;

  // Sends the form as a Precognition request: the server checks the fields `only` names, and
  // saves nothing. Gives what is wrong by field, or null when the server didn't say. A file goes
  // only with the whole form.
  function checkFields(form, only, signal) {
    var sent = new URLSearchParams();
    new FormData(form).forEach(function (value, key) {
      if (typeof value === "string") sent.append(key, value);
    });
    var headers = { "Precognition": "true", "Precognition-Validate-Only": only.join(",") };
    return nv.panelFetch(form, form.getAttribute("action"), { method: "POST", body: sent, headers: headers, signal: signal }).then(function (response) {
      if (response.status === 204) return {};
      if (response.status !== 422) return null;
      return response.json().then(function (said) { return said.errors || null; });
    });
  }

  // The rows of a list as the server counts them, which leaves out those nobody filled in.
  function sentRows(box) {
    return Array.prototype.filter.call(box.querySelectorAll("[data-repeat-list] > [data-repeat-row]"), function (row) { return !nv.isBlankRow(row); });
  }

  // The control of `form` an error is about: of `name` as it is sent, else one of the field's,
  // as of a list as a whole.
  function controlOf(form, name, field) {
    var controls = Array.prototype.filter.call(form.elements, function (control) { return control.type !== "hidden"; });
    return controls.find(function (control) { return control.name === name; }) ||
      controls.find(function (control) { return control.name && control.name.split("[")[0] === field; }) ||
      // A morph-to's record is chosen once its kind is.
      form.querySelector('[data-morph="' + CSS.escape(field) + '"] select');
  }

  // Puts `message` under what the error `key` is about, such as `lines.0.quantity`, and gives back
  // the field, the row's cell or the row it is under; nothing when there is no place for it.
  function showFieldError(form, key, message) {
    var parts = key.split(".");
    var box = form.querySelector('[data-repeat-name="' + CSS.escape(parts[0]) + '"]');
    var row = box && parts.length > 1 && sentRows(box)[parts[1]];
    var control = row && parts.length > 2
      ? Array.prototype.find.call(row.querySelectorAll("[name]"), function (control) { return control.type !== "hidden" && control.name.endsWith("[" + parts[2] + "]"); })
      : !box && controlOf(form, parts[0], parts[0]);
    var field = (box || control) && (box || control).closest(".nv-field");
    if (!field) return null;
    var cell = row && control && control.closest(".nv-row-cell");
    var tag = field.querySelector("[data-tags]") && parts.length > 1 && field.querySelectorAll("[data-tags-list] > [data-tag]")[parts[1]];
    if (tag) {
      tag.classList.add("is-invalid");
      message = "«" + tag.querySelector(".nv-tag-text").textContent + "»: " + message;
    }
    var line = document.importNode(document.getElementById("nv-wrong-line").content.firstElementChild, true);
    line.className = "nv-field-error";
    line.querySelector("span").textContent = message;
    field.classList.add("is-invalid");
    if (cell || row) (cell || row).classList.add("is-invalid");
    if (control) {
      var frame = control.closest(".nv-control");
      if (frame) frame.classList.add("is-invalid");
      control.setAttribute("aria-invalid", "true");
      if (control.id) {
        line.id = control.id + "-error";
        control.setAttribute("aria-describedby", describedBy(control).concat(line.id).join(" "));
      }
    }
    (cell || row || field.querySelector(":scope > .nv-field-control") || field).appendChild(line);
    return cell || row || field;
  }

  // What describes the control besides its error.
  function describedBy(control) {
    return (control.getAttribute("aria-describedby") || "").split(" ").filter(function (id) { return id && id !== control.id + "-error"; });
  }

  // Takes away what is said to be wrong with a field, or with one cell of a list's row.
  function clearFieldError(holder) {
    holder.querySelectorAll(".nv-field-error").forEach(function (line) { line.remove(); });
    nv.within(holder, ".is-invalid").forEach(function (element) { element.classList.remove("is-invalid"); });
    holder.querySelectorAll("[aria-invalid]").forEach(function (control) {
      control.removeAttribute("aria-invalid");
      var rest = describedBy(control).join(" ");
      if (rest) control.setAttribute("aria-describedby", rest);
      else control.removeAttribute("aria-describedby");
    });
    // The row and the list around a cell are wrong while something else in them is.
    [".nv-row", ".nv-field"].forEach(function (around) {
      var element = holder.parentElement.closest(around);
      if (element && !element.querySelector(".nv-field-error")) element.classList.remove("is-invalid");
    });
  }

  // A field is checked once the user leaves it changed, not while they first type in it; one
  // already said to be wrong, as they put it right. Each check asks about every field said to be
  // wrong too: a rule may look at another field, such as an end at its start. One nobody touched
  // isn't asked about, so it isn't said to be missing before the form is sent.

  // What an error is shown in: the field of `control`, or its cell in a list's row. None for what
  // is checked only when the form is sent.
  function holderOf(control) {
    var form = control.form;
    if (!form || !form.hasAttribute("data-precognitive")) return null;
    if (!control.name || control.name.charAt(0) === "_" || /^(hidden|file|password|submit)$/.test(control.type)) return null;
    var cell = control.closest(".nv-row-cell");
    return cell && !cell.closest(".is-pairs") ? cell : control.closest(".nv-field");
  }

  // What the server calls what is in `holder`; nothing for a row nobody filled in.
  function keysOf(holder) {
    var controls = Array.prototype.filter.call(holder.querySelectorAll("[name]"), function (control) { return holderOf(control); });
    if (holder.matches(".nv-row-cell")) {
      var row = holder.closest("[data-repeat-row]");
      var at = sentRows(row.closest("[data-repeat]")).indexOf(row);
      if (at < 0 || !controls.length) return [];
      var name = controls[0].name;
      return [name.split("[")[0] + "." + at + "." + name.slice(name.lastIndexOf("[") + 1, -1)];
    }
    return controls.map(function (control) { return control.name.split("[")[0]; })
      .filter(function (name, at, names) { return names.indexOf(name) === at; });
  }

  // `changed` waits to be asked about; `asked` is on its way.
  function checksOf(form) {
    if (!form.fieldChecks) form.fieldChecks = { changed: new Set(), asked: new Set(), request: null, timer: null };
    return form.fieldChecks;
  }

  function dropChecks(form) {
    var checks = form.fieldChecks;
    if (!checks) return;
    clearTimeout(checks.timer);
    if (checks.request) checks.request.abort();
    form.fieldChecks = null;
  }

  function later(form, wait) {
    var checks = checksOf(form);
    clearTimeout(checks.timer);
    checks.timer = setTimeout(function () { ask(form); }, wait);
  }

  function ask(form) {
    var checks = form.fieldChecks;
    if (!checks || !form.isConnected) return;
    if (nv.isHeld()) return later(form, 500);
    if (checks.request) checks.request.abort();
    var holders = new Set(checks.changed);
    checks.asked.forEach(function (holder) { holders.add(holder); });
    form.querySelectorAll(".nv-field-error").forEach(function (line) {
      var holder = line.closest(".nv-row-cell") || line.closest(".nv-field");
      if (holder && !holder.closest(".is-pairs")) holders.add(holder);
    });
    checks.changed.clear();
    checks.asked = new Set();
    var only = [];
    holders.forEach(function (holder) {
      if (!holder.isConnected || holder.closest("[hidden]")) return;
      var keys = keysOf(holder);
      if (!keys.length) return;
      checks.asked.add(holder);
      only = only.concat(keys);
    });
    checks.request = null;
    if (!only.length) return;
    var request = checks.request = new AbortController();
    checkFields(form, only, request.signal).then(function (errors) {
      whenReleased(function () {
        if (form.fieldChecks !== checks || checks.request !== request) return;
        checks.request = null;
        if (errors && form.isConnected) show(form, checks.asked, errors);
        checks.asked = new Set();
      });
    }).catch(function () {
      // Not checked now: it is when the form is sent.
      if (checks.request !== request) return;
      checks.request = null;
      checks.asked = new Set();
    });
  }

  // What was typed in meanwhile has left `asked`: the answer is late for it.
  function show(form, asked, errors) {
    var said = [];
    asked.forEach(function (holder) {
      if (!holder.isConnected) return;
      var keys = keysOf(holder);
      var before = Array.prototype.map.call(holder.querySelectorAll(".nv-field-error"), function (line) { return line.textContent.trim(); });
      clearFieldError(holder);
      Object.keys(errors).forEach(function (key) {
        var about = keys.some(function (name) { return key === name || key.indexOf(name + ".") === 0; });
        if (!about || !showFieldError(form, key, errors[key][0])) return;
        if (before.indexOf(errors[key][0]) === -1) said.push(errors[key][0]);
      });
    });
    if (said.length) nv.announce(said.join(" "));
    // The list over a form sent back says what was wrong then.
    var summary = !form.querySelector(".nv-field-error") && form.querySelector(".nv-error-summary");
    if (summary) summary.closest(".nv-callout").remove();
  }

  // An error line moves what is below it: not while a button there is being pressed, whose click
  // would miss it.
  var pressed = false;
  document.addEventListener("pointerdown", function () { pressed = true; }, true);
  ["pointerup", "pointercancel"].forEach(function (name) {
    document.addEventListener(name, function () { pressed = false; }, true);
  });
  function whenReleased(run) {
    if (pressed) setTimeout(function () { whenReleased(run); }, 50);
    else run();
  }

  document.addEventListener("change", function (event) {
    var holder = event.target.name && holderOf(event.target);
    if (!holder) return;
    checksOf(event.target.form).changed.add(holder);
    later(event.target.form, 0);
  });

  document.addEventListener("input", function (event) {
    var holder = event.target.name && holderOf(event.target);
    if (!holder) return;
    var form = event.target.form;
    checksOf(form).asked.delete(holder);
    if (!holder.querySelector(".nv-field-error")) return;
    checksOf(form).changed.add(holder);
    later(form, 500);
  });

  // The form itself is checked now.
  document.addEventListener("submit", function (event) { dropChecks(event.target); }, true);
});

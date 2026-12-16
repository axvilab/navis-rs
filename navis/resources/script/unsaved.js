// Changes not saved yet, and a form sent back with what is wrong.
NavisParts.push(function unsaved(nv) {
  "use strict";

  // For the other files.
  nv.hasChanges = hasChanges;
  nv.unsavedForm = unsavedForm;
  nv.unsavedAsking = unsavedAsking;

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
        // Left as the user has it while the page around it came again (filters.js).
        if (form.unsavedKept) {
          form.unsavedKept = false;
          return;
        }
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
    // One that only opens a page, such as the panel's search, leaves as a link does: it asks.
    if (form.method === "get") return;
    if (form.matches && !form.matches("[hx-post], [hx-get], [data-hx-post], [data-hx-get]")) sendingAway = true;
  });
  window.addEventListener("pageshow", function () { sendingAway = false; });
  // The browser asks before it sends a form for a file too, as it can't tell yet that the page stays.
  nv.staysHere = function () {
    sendingAway = true;
    setTimeout(function () { sendingAway = false; }, 1000);
  };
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
  // Links inside the panel, and a button whose action opens a page of its own, ask in the
  // panel's dialog; "Confirm" leaves the changes and goes on.
  document.addEventListener("click", function (event) {
    var link = event.target.closest && event.target.closest("a[href], [data-leaves]");
    if (!link || link.target === "_blank" || event.ctrlKey || event.metaKey || event.shiftKey) return;
    // A part of this page, such as a form's tab or a field named in the list of what is wrong.
    if ((link.getAttribute("href") || "").charAt(0) === "#") return;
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
    if (nv.askToConfirm(link, unsavedAsking(form))) {
      event.preventDefault();
      event.stopImmediatePropagation();
    }
  }, true);
});

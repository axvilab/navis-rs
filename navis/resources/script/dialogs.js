// Dialogs, and the question before an action.
NavisParts.push(function dialogs(nv) {
  "use strict";

  // For the other files.
  nv.openModal = openModal;
  nv.closeModal = closeModal;
  nv.askToConfirm = askToConfirm;

  var root = document.documentElement;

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
    dialog.querySelectorAll("textarea[data-autosize]").forEach(nv.autosize);
    // The browser focuses the first control, the close button; the window takes the
    // focus instead, unless a control asks for it with autofocus.
    var window_ = dialog.querySelector(".nv-modal-window");
    var wanted = dialog.querySelector("[autofocus]");
    if (wanted && wanted.tomselect) nv.focusClosed(wanted.tomselect);
    else if (window_ && document.activeElement !== wanted) window_.focus({ preventScroll: true });
  }

  // A phone's keyboard covers the foot of the page without making it shorter. A window and a
  // form that keep their buttons in view stand above it, by how much it covers. A page the user
  // zoomed shows less of itself too, with no keyboard.
  var viewport = window.visualViewport;
  function measureKeyboard(event) {
    var covered = viewport.scale > 1.01 ? 0 : Math.round(window.innerHeight - viewport.height - viewport.offsetTop);
    if (covered > 0) root.style.setProperty("--nv-keyboard", covered + "px");
    else root.style.removeProperty("--nv-keyboard");
    // The field being typed in stays in sight in the room that is left.
    var field = document.activeElement;
    if (event.type === "resize" && covered > 0 && field && field.closest(".nv-form.is-footer-sticky")) field.scrollIntoView({ block: "nearest" });
  }
  if (viewport) {
    viewport.addEventListener("resize", measureKeyboard);
    viewport.addEventListener("scroll", measureKeyboard);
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
    var form = dialog && nv.unsavedForm(dialog);
    if (!form) return false;
    var closer = dialog.querySelector("[data-modal-close]");
    if (!closer) return false;
    return askToConfirm(closer, nv.unsavedAsking(form));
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
      nv.dropDetached();
    }
  }, true);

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
    var about = element.dataset.confirmDescription;
    if (list) {
      var count = nv.selectedCount(list);
      // Of all that match most aren't on the page: where the question doesn't say how many, the
      // line under it does.
      if (bar.querySelector("[data-all-matching]:checked") && !/:count/.test(question || "")) {
        about = bar.querySelector("[data-bulk-count]").textContent + (about ? " · " + about : "");
      }
      if (question) question = nv.countForm(question, count);
      if (about) about = nv.countForm(about, count);
    }
    dialog.querySelector(".nv-modal-heading").textContent = (asking && asking.heading) || question || labelOf(element);
    // A question of its own needs no "Are you sure?" under it: only what it was given to say.
    var description = dialog.querySelector(".nv-modal-description");
    description.textContent = (asking && asking.description) || about || (question ? "" : defaults.description);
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
});

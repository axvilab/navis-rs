// Tooltips, keyboard shortcuts and the hints that show their keys.
NavisParts.push(function hints(nv) {
  "use strict";

  // For the other files.
  nv.showTooltip = showTooltip;
  nv.hideTooltip = hideTooltip;
  nv.showKeyHints = showKeyHints;

  var root = document.documentElement;

  // Tooltips: the rail's labels beside its items, and any `data-tooltip` above its
  // element; on hover and keyboard focus.
  var tooltip = null;

  function tooltipFor(target) {
    if (!target || !target.closest) return null;
    var item = target.closest("#nv-sidebar [data-label]");
    if (item && !nv.narrow.matches && root.dataset.sidebar === "collapsed") {
      return { element: item, text: item.dataset.label, beside: true };
    }
    // A copy button that just copied says so, whatever its usual tooltip.
    var tipped = target.closest("[data-tooltip], [data-copy-feedback]");
    // In a notice the reason stands under the button already.
    if (tipped && tipped.matches(".nv-notification [data-refused]")) return null;
    return tipped ? { element: tipped, text: tipped.dataset.copyFeedback || tipped.dataset.tooltip, beside: false } : null;
  }

  function showTooltip(found) {
    // Nor over what is being dragged, whose grip stays under the pointer.
    if (!found || !found.text || document.querySelector(".is-dragging")) return;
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
      if (found && !(nv.dropdownOf(found.element) && nv.dropdownOf(found.element).classList.contains("is-open"))) showTooltip(found);
    });
  });
  ["mouseout", "focusout"].forEach(function (type) {
    document.addEventListener(type, function (event) {
      if (tooltipFor(event.target)) hideTooltip();
    });
  });
  // Pressing what the user may not do now says why again: a finger has no pointer to rest, and
  // not every browser focuses a button it presses.
  document.addEventListener("click", function (event) {
    var refused = event.target.closest && event.target.closest("[data-refused]");
    if (refused) showTooltip(tooltipFor(refused));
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
});

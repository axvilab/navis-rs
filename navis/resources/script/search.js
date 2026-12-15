// The search over the whole panel: the list under its box in the top bar, and the keys that
// lead to it.
NavisParts.push(function search(nv) {
  "use strict";

  // For the other files.
  nv.setUpSearch = setUpSearch;

  // The box is a form that opens the page of results. Here it is a combobox: as typing pauses,
  // the first results are listed under it, fetched from the page's own address. The focus stays
  // in the box; the arrows move a mark through the list (`aria-activedescendant`), Enter opens
  // what is marked, or the page when nothing is, and Escape closes the list.
  var SHORTEST = 2;
  var SPINNER_DELAY = 150;

  var waiting = null; // The pause in typing.
  var request = null; // The one whose answer may be shown.
  var listed = ""; // The term the list is of.

  function box() {
    return document.querySelector("[data-find]");
  }
  function part(name) {
    var root = box();
    return root && root.querySelector("[data-find-" + name + "]");
  }
  function typed() {
    return part("input").value.trim();
  }
  function isOpen() {
    return !part("list").hidden;
  }
  function options() {
    return Array.prototype.slice.call(part("list").querySelectorAll('[role="option"]'));
  }
  function marked() {
    return part("list").querySelector('[aria-selected="true"]');
  }

  // The box and its list say what they are only here: without this script it is a plain search
  // box. A new page brings the server's box back, closed.
  function setUpSearch() {
    var input = part("input");
    listed = "";
    drop();
    if (!input) return;
    input.setAttribute("role", "combobox");
    input.setAttribute("aria-autocomplete", "list");
    input.setAttribute("aria-haspopup", "listbox");
    input.setAttribute("aria-controls", part("list").id);
    close();
  }

  // A screen reader says how many there are, or that nothing was found, each time it opens.
  function open() {
    var list = part("list");
    var answer = list.querySelector("[data-said]");
    list.hidden = false;
    part("input").setAttribute("aria-expanded", "true");
    part("said").textContent = answer ? answer.dataset.said : list.textContent.trim();
  }

  function close() {
    if (!box()) return;
    mark(null);
    part("list").hidden = true;
    part("said").textContent = "";
    part("input").setAttribute("aria-expanded", "false");
  }

  function mark(option) {
    var before = marked();
    if (before) before.setAttribute("aria-selected", "false");
    if (!option) {
      part("input").removeAttribute("aria-activedescendant");
      return;
    }
    option.setAttribute("aria-selected", "true");
    part("input").setAttribute("aria-activedescendant", option.id);
    option.scrollIntoView({ block: "nearest" });
  }

  // Forgets what is on its way: its answer, if one still comes, is nobody's.
  function drop() {
    clearTimeout(waiting);
    waiting = null;
    if (request) request.abort();
    request = null;
    showBusy(false);
  }

  var busyTimer = null;
  function showBusy(busy) {
    clearTimeout(busyTimer);
    var field = box() && box().querySelector(".nv-search-field");
    if (!field) return;
    if (busy) busyTimer = setTimeout(function () { field.classList.add("is-searching"); }, SPINNER_DELAY);
    else field.classList.remove("is-searching");
  }

  function askAfter(pause) {
    drop();
    // What was marked was found for what stood there before.
    mark(null);
    if (Array.from(typed()).length < SHORTEST) {
      listed = "";
      close();
      return;
    }
    waiting = setTimeout(ask, pause);
  }

  function ask() {
    // What the user sends goes first, as with the live blocks: see live.js.
    if (nv.isHeld()) {
      waiting = setTimeout(ask, 500);
      return;
    }
    waiting = null;
    var term = typed();
    var mine = new AbortController();
    request = mine;
    showBusy(true);
    var url = box().dataset.url + "?_part=list&q=" + encodeURIComponent(term);
    nv.panelFetch(null, url, { signal: mine.signal }).then(function (response) {
      return response.ok ? response.text() : null;
    }).catch(function () {
      return null;
    }).then(function (html) {
      // A newer one took its place, or the user left the box.
      if (request !== mine) return;
      request = null;
      showBusy(false);
      show(html, term);
    });
  }

  function show(html, term) {
    var list = part("list");
    mark(null);
    if (html === null) list.replaceChildren(part("failed").content.cloneNode(true));
    else list.innerHTML = html;
    list.scrollTop = 0;
    // A failed one is asked for again as the user comes back to the box.
    listed = html === null ? "" : term;
    open();
  }

  // Back in the box: what it found last, or, when the text changed since, what it finds now.
  function comeBack() {
    if (isOpen() || request) return;
    if (listed && listed === typed()) open();
    else askAfter(0);
  }

  function isInput(element) {
    return !!element && !!element.matches && element.matches("[data-find-input]");
  }

  document.addEventListener("input", function (event) {
    if (isInput(event.target) && !event.isComposing) askAfter(Number(box().dataset.pause));
  });
  // A word composed from several keys, as in Japanese, is typed once it is chosen.
  document.addEventListener("compositionend", function (event) {
    if (isInput(event.target)) askAfter(Number(box().dataset.pause));
  });
  document.addEventListener("click", function (event) {
    if (isInput(event.target)) comeBack();
  });

  document.addEventListener("keydown", function (event) {
    if (!isInput(event.target) || event.isComposing) return;
    if ((event.key === "ArrowDown" || event.key === "ArrowUp") && !event.altKey) {
      event.preventDefault();
      if (isOpen()) move(event.key === "ArrowDown" ? 1 : -1);
      else comeBack();
    } else if (event.key === "Enter" && isOpen() && marked()) {
      event.preventDefault();
      // As a click does: with Ctrl or Cmd in a new tab, and asking about changes not saved.
      marked().dispatchEvent(new MouseEvent("click", {
        bubbles: true, cancelable: true, view: window, ctrlKey: event.ctrlKey, metaKey: event.metaKey, shiftKey: event.shiftKey,
      }));
    } else if (event.key === "Escape" && (isOpen() || request || waiting)) {
      // Only the list: the text stays, and what else listens for Escape stays as it is.
      event.preventDefault();
      drop();
      close();
    }
  });

  // Past the last one the mark leaves the list, so Enter opens the page again; then it starts over.
  function move(step) {
    var all = options();
    if (!all.length) return;
    var at = all.indexOf(marked());
    var next = at === -1 ? (step > 0 ? 0 : all.length - 1) : at + step;
    mark(all[next] || null);
  }

  // A press on the list leaves the focus in the box.
  document.addEventListener("mousedown", function (event) {
    if (event.target.closest && event.target.closest("[data-find-list]")) event.preventDefault();
  });
  document.addEventListener("focusout", function (event) {
    if (!isInput(event.target)) return;
    var to = event.relatedTarget;
    if (to && to.closest && to.closest("[data-find]")) return;
    drop();
    close();
  });
  document.addEventListener("submit", function (event) {
    if (box() && box().contains(event.target)) drop();
  });
  window.addEventListener("pageshow", function (event) {
    if (event.persisted) close();
  });

  document.addEventListener("navis:sending", function () {
    if (!request) return;
    drop();
    waiting = setTimeout(ask, 500);
  });

  // Ctrl+K, Cmd+K and "/" lead to the box, unless the user is typing somewhere or a dialog is
  // open. Where the layout writes other letters, K is the key in its place.
  document.addEventListener("keydown", function (event) {
    if (!event.key || event.defaultPrevented || event.altKey || event.isComposing) return;
    var mod = event.ctrlKey || event.metaKey;
    var isK = !event.shiftKey && (event.key.toLowerCase() === "k" || (event.code === "KeyK" && !/^[a-z]$/i.test(event.key)));
    if (mod ? !isK : event.key !== "/") return;
    var target = document.querySelectorAll("[data-search-keys]");
    target = Array.prototype.find.call(target, function (element) {
      return element.getClientRects().length > 0 && !element.closest("[inert]");
    });
    if (!target || document.querySelector("dialog[open]")) return;
    var here = document.activeElement;
    if (isTyping(here) && !(mod && here === target)) return;
    event.preventDefault();
    // Where the box has no room, the link to its page stands for it.
    if (target.matches("a")) return target.click();
    target.focus();
    target.select();
  });

  function isTyping(element) {
    return !!element && (element.isContentEditable || element.matches(
      "textarea, select, input:not([type=checkbox], [type=radio], [type=button], [type=submit], [type=reset], [type=file], [type=range], [type=color])"
    ));
  }
});

// The bell: how many notices aren't read, kept up while the page is open, and its list.
NavisParts.push(function bell(nv) {
  "use strict";

  var PACE = 30000;
  // Nobody is there: the number waits, and the session may end as it would without the bell.
  var AWAY = 10 * 60000;
  var usedAt = Date.now();
  var askedAt = Date.now();
  // The background request on its way. What the user marks as read isn't one: it is never dropped.
  var asking = null;
  var listOwed = false;
  var marking = Promise.resolve();
  var toMark = 0;

  ["pointerdown", "keydown", "wheel"].forEach(function (name) {
    document.addEventListener(name, function () { usedAt = Date.now(); }, { capture: true, passive: true });
  });

  function bellOf() {
    return document.querySelector("[data-bell]");
  }

  // Once a second: whether it is time to ask, unless nobody sees the tab or the user is sending
  // something, which goes first, as before a live block.
  setInterval(function () {
    var bell = bellOf();
    if (!bell || asking || toMark || document.visibilityState !== "visible" || nv.isHeld()) return;
    if (listOwed) askForList(bell);
    else if (Date.now() - askedAt >= PACE && Date.now() - usedAt < AWAY) ask(bell.dataset.countUrl, json, showCount);
  }, 1000);

  document.addEventListener("navis:sending", function () {
    if (asking) asking.abort();
  });

  function send(url, options) {
    options.headers = { "Navis-Bell": "1", "X-Requested-With": "XMLHttpRequest" };
    return nv.panelFetch(null, url, options).then(function (response) {
      if (!response.ok) throw new Error(response.status);
      return response;
    });
  }

  function ask(url, read, show) {
    if (asking) asking.abort();
    var own = asking = new AbortController();
    return send(url, { signal: own.signal }).then(read).then(function (answer) {
      if (asking === own) show(answer);
    }).catch(function () {
      // No answer: asked again at the next turn, or when the list is opened again.
    }).then(function () {
      askedAt = Date.now();
      if (asking === own) asking = null;
    });
  }

  function askForList(bell) {
    listOwed = false;
    ask(bell.dataset.latestUrl, text, showLatest);
  }

  function json(response) {
    return response.json();
  }

  function text(response) {
    return response.text();
  }

  function showCount(unread) {
    var count = document.querySelector("[data-bell-count]");
    if (!count) return;
    count.textContent = unread > 99 ? "99+" : unread;
    count.hidden = !unread;
  }

  function showLatest(html) {
    var bell = bellOf();
    var latest = bell && bell.querySelector("[data-bell-latest]");
    if (!latest) return;
    var focused = latest.contains(document.activeElement);
    latest.innerHTML = html;
    // The page's links and the buttons that run an action work there too.
    if (window.htmx) window.htmx.process(latest);
    showCount(Number(latest.querySelector("[data-unread]").dataset.unread));
    if (focused) bell.querySelector("[data-dropdown-panel]").focus({ preventScroll: true });
    var dropdown = nv.dropdownOf(latest);
    if (dropdown.open) nv.placeDropdown(dropdown);
  }

  // `toggle` doesn't bubble.
  document.addEventListener("toggle", function (event) {
    var bell = event.target.closest && event.target.closest("[data-bell]");
    if (!bell) return;
    listOwed = event.target.open;
    if (listOwed && !nv.isHeld() && !toMark) askForList(bell);
  }, true);

  // Marked as read from the list, which stays open: one after another, the list drawn after the
  // last. On the page of all of them the form is sent as any other.
  document.addEventListener("submit", function (event) {
    var form = event.target;
    if (!form.matches("[data-bell] [data-bell-read]")) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    if (asking) asking.abort();
    var sent = new URLSearchParams(new FormData(form));
    toMark += 1;
    marking = marking.then(function () {
      return send(form.action, { method: "POST", body: sent, keepalive: true }).then(text);
    }).then(function (html) {
      toMark -= 1;
      if (!toMark) showLatest(html);
    }, function () {
      toMark -= 1;
      listOwed = true;
    });
  }, true);
});

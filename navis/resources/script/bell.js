// The bell: how many notices aren't read, kept up while the page is open, and its list.
NavisParts.push(function bell(nv) {
  "use strict";

  var PACE = 30000;
  var askedAt = Date.now();
  var asking = null;

  function bellOf() {
    return document.querySelector("[data-bell]");
  }

  // Once a second: whether it is time to ask, unless nobody sees the tab or the user is sending
  // something, which goes first, as before a live block.
  setInterval(function () {
    var bell = bellOf();
    if (!bell || asking || document.visibilityState !== "visible" || nv.isHeld()) return;
    if (Date.now() - askedAt < PACE) return;
    ask(bell.dataset.countUrl, {}, function (response) { return response.json(); }, showCount);
  }, 1000);

  document.addEventListener("navis:sending", function () {
    if (asking) asking.abort();
  });

  function ask(url, options, read, show) {
    if (asking) asking.abort();
    var own = asking = new AbortController();
    options.signal = own.signal;
    options.headers = { "Navis-Bell": "1" };
    nv.panelFetch(null, url, options).then(function (response) {
      if (!response.ok) throw new Error(response.status);
      return read(response);
    }).then(show).catch(function () {
      // No answer: asked again at the next turn, or when the list is opened again.
    }).then(function () {
      askedAt = Date.now();
      if (asking === own) asking = null;
    });
  }

  function showCount(unread) {
    var count = document.querySelector("[data-bell-count]");
    if (!count) return;
    count.textContent = unread > 99 ? "99+" : unread;
    count.hidden = !unread;
  }

  function text(response) {
    return response.text();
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
    if (bell && event.target.open) ask(bell.dataset.latestUrl, {}, text, showLatest);
  }, true);

  // Marked as read from the list, which stays open. On the page of all of them the form is sent
  // as any other.
  document.addEventListener("submit", function (event) {
    var form = event.target;
    if (!form.matches("[data-bell] [data-bell-read]")) return;
    event.preventDefault();
    event.stopPropagation();
    ask(form.action, { method: "POST", body: new URLSearchParams(new FormData(form)) }, text, showLatest);
  }, true);
});

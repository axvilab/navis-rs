// Notices that follow a batch of queued jobs: their bars move, and each turns into the news of
// how its batch ended.
NavisParts.push(function progress(nv) {
  "use strict";

  // For the other files.
  nv.follow = follow;
  nv.putAway = putAway;

  // How often the server is asked: quickly at first, then at leisure.
  var QUICK = 2000;
  var SLOW = 10000;
  var QUICK_FOR = 60000;
  var asking = null;
  var askedAt = 0;

  function notices() {
    return Array.prototype.slice.call(document.querySelectorAll(".nv-notification[data-batch]"));
  }

  // What this tab did with a batch's notice, kept over its pages: `shown`, so a screen reader
  // isn't told of it again on each, or `closed`.
  function kept(item) {
    return nv.recall("sessionStorage", "nv-batch:" + item.dataset.batch);
  }

  function keep(item, state) {
    nv.remember("sessionStorage", "nv-batch:" + item.dataset.batch, state);
  }

  // A new notice of a batch. One closed while its batch ran stays out of sight, and still brings
  // the news at the end.
  function follow(item, batch) {
    notices().forEach(function (other) { if (other.dataset.batch === batch) other.remove(); });
    item.dataset.batch = batch;
    item.followedAt = Date.now();
    var before = kept(item);
    if (before) item.setAttribute("aria-live", "off");
    item.hidden = before === "closed";
    if (!before) keep(item, "shown");
  }

  function putAway(item) {
    keep(item, "closed");
    item.hidden = true;
  }

  // Once a second: whether it is time to ask, unless nobody sees the tab or the user is sending
  // something, which goes first, as before a live block.
  setInterval(function () {
    var items = notices();
    if (!items.length || asking || document.visibilityState !== "visible" || nv.isHeld()) return;
    var quick = items.some(function (item) { return Date.now() - item.followedAt < QUICK_FOR; });
    // Half a look early rather than a whole one late.
    if (Date.now() - askedAt >= (quick ? QUICK : SLOW) - 500) ask(items);
  }, 1000);

  document.addEventListener("navis:sending", function () {
    if (asking) asking.abort();
  });

  function address(items) {
    var batches = items.map(function (item) { return item.dataset.batch; });
    return document.body.dataset.panel + "/_batches/" + batches.join(",");
  }

  function ask(items) {
    asking = new AbortController();
    send(address(items), { signal: asking.signal }).then(function (views) {
      show(items, views);
    }).catch(function () {
      // No answer: asked again at the next turn.
    }).then(function () {
      asking = null;
      askedAt = Date.now();
    });
  }

  function send(url, options) {
    options.headers = { "X-Requested-With": "XMLHttpRequest" };
    return nv.panelFetch(null, url, options).then(function (response) {
      if (!response.ok) throw new Error(response.status);
      return response.json();
    });
  }

  function show(items, views) {
    items.forEach(function (item) {
      if (!document.contains(item)) return;
      var view = views.filter(function (view) { return view.batch === item.dataset.batch; })[0];
      if (view && view.progress) moved(item, view.progress);
      else ended(item, view);
    });
  }

  // Morphed, so the bar glides and the focus stays on "Stop".
  function moved(item, html) {
    window.Idiomorph.morph(item.querySelector(".nv-notification-progress"), html, { morphStyle: "innerHTML" });
  }

  // A new notice, which a screen reader hears. A batch that is gone, or whose user signed out in
  // another tab, has no news.
  function ended(item, view) {
    try { sessionStorage.removeItem("nv-batch:" + item.dataset.batch); } catch (error) {}
    var focused = item.contains(document.activeElement);
    item.remove();
    var news = view && nv.notify(view);
    if (news && focused) news.querySelector(".nv-notification-close").focus();
  }

  // "Stop", after its question was answered. Its link leads to the page that asks, which is also
  // where the user goes when it can't be stopped from here.
  document.addEventListener("click", function (event) {
    var stop = event.target.closest && event.target.closest("[data-batch-stop]");
    var item = stop && stop.closest(".nv-notification");
    if (!item) return;
    event.preventDefault();
    if (stop.getAttribute("aria-busy")) return;
    stop.setAttribute("aria-busy", "true");
    stop.classList.add("is-submitting");
    if (asking) asking.abort();
    var body = new URLSearchParams();
    body.set("_token", document.body.dataset.csrf || "");
    send(stop.href, { method: "POST", body: body }).then(function (views) {
      show([item], views);
    }).catch(function () {
      location.href = stop.href;
    });
  });
});

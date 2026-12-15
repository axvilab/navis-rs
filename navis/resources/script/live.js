// Live blocks: fetched when scrolled to, and again at their pace.
NavisParts.push(function live(nv) {
  "use strict";

  // For the other files. Another background request keeps out of the way as a block does: it
  // isn't sent while `isHeld()`, and drops the one on its way at `navis:sending`.
  nv.isLive = isLive;
  nv.isHeld = isHeld;

  function isLive(element) {
    return !!element && !!element.hasAttribute && element.hasAttribute("data-live");
  }

  function blocks() {
    return Array.prototype.slice.call(document.querySelectorAll("[data-live]"));
  }

  function isFetching(block) {
    return block.classList.contains("htmx-request");
  }

  function fetchNow(block) {
    window.htmx.trigger(block, "navis:live");
  }

  // The server saves the session whole at the end of each request, the last one winning: a block
  // fetched beside a form's save could put back the session from before it, and the notice, what
  // was wrong or a new sign-in would be lost. So what the user sends goes first, from any tab, as
  // they share the session: the blocks on their way are dropped, which the server then doesn't
  // save, and asked for again after the answer.
  var HOLD = 10000;
  var heldUntil = 0;
  var tabs = window.BroadcastChannel ? new BroadcastChannel("navis:sending") : null;
  if (tabs) tabs.onmessage = hold;

  function hold() {
    heldUntil = Date.now() + HOLD;
    dropFetches();
  }

  function dropFetches() {
    // The search's list and the batches' progress are fetched beside what the user sends too:
    // search.js, progress.js.
    document.dispatchEvent(new CustomEvent("navis:sending"));
    blocks().filter(isFetching).forEach(function (block) {
      block.liveOwed = true;
      window.htmx.trigger(block, "htmx:abort");
    });
  }

  function isHeld() {
    return Date.now() < heldUntil || !!document.querySelector(".htmx-request:not([data-live])");
  }

  document.addEventListener("submit", function (event) {
    if (event.target.method === "get") return;
    dropFetches();
    if (tabs) tabs.postMessage("sending");
    // Sent by HTMX the form shows when its answer is there; the browser's own leaves the page.
    setTimeout(function () { if (!event.defaultPrevented) hold(); }, 0);
  }, true);

  document.addEventListener("htmx:beforeRequest", function (event) {
    var block = event.detail.elt;
    if (isLive(block)) {
      if (!isHeld()) return;
      event.preventDefault();
      block.liveOwed = true;
    } else if (!event.defaultPrevented) {
      dropFetches();
      if (tabs && event.detail.requestConfig.verb !== "get") tabs.postMessage("sending");
    }
  });

  // Once a second: the blocks whose time has come, unless nobody sees the tab.
  setInterval(function () {
    if (document.visibilityState !== "visible" || isHeld()) return;
    blocks().forEach(function (block) {
      if (!block.liveAt) block.liveAt = Date.now();
      if (!isFetching(block) && isDue(block) && !isInUse(block)) fetchNow(block);
    });
  }, 1000);

  // A menu open in the block, a button of it held down, or one whose question is being answered:
  // the block stays as it is until the user is done, and comes right after.
  function isInUse(block) {
    if (block.querySelector("[data-dropdown].is-open, :active")) return true;
    var dialog = document.getElementById("nv-confirm");
    return !!dialog && dialog.open && !!dialog.confirmFor && block.contains(dialog.confirmFor);
  }

  function isDue(block) {
    if (block.liveOwed) return true;
    // A lazy block not scrolled to yet.
    if (block.querySelector(":scope > .nv-live-wait")) return false;
    var pace = Number(block.dataset.refresh) * 1000;
    // Half a look early rather than a whole one late.
    return pace > 0 && !block.liveStopped && Date.now() - block.liveAt >= pace - 500;
  }

  document.addEventListener("htmx:configRequest", function (event) {
    if (isLive(event.detail.elt)) event.detail.elt.liveOwed = false;
  });

  document.addEventListener("htmx:afterRequest", function (event) {
    if (isLive(event.detail.elt)) event.detail.elt.liveAt = Date.now();
  });

  // A refresh leaves the focus where it is, and still draws what is in the focused link or
  // button anew; only a field being typed in keeps its text.
  document.addEventListener("htmx:beforeSwap", function (event) {
    var block = event.detail.target;
    var active = document.activeElement;
    var typing = !!active && active.matches("input, textarea, select");
    if (window.Idiomorph) window.Idiomorph.defaults.ignoreActiveValue = !isLive(block) || typing;
    if (!isLive(block)) return;
    // The page changed under the request: the answer is another block's, and this one is asked for.
    // Or the user began something in the block meanwhile.
    if (event.detail.requestConfig.path !== block.getAttribute("hx-get") || isInUse(block)) {
      event.detail.shouldSwap = false;
      block.liveOwed = true;
    }
    block.liveHadFocus = block.contains(active);
  });

  document.addEventListener("htmx:afterSwap", function (event) {
    if (!isLive(event.detail.target)) return;
    event.detail.target.removeAttribute("data-stale");
    keepFocus(event.detail.target);
  });

  // What had the focus is gone: the block takes it, so the keyboard goes on from here.
  function keepFocus(block) {
    if (block.liveHadFocus && !block.contains(document.activeElement)) block.focus({ preventScroll: true });
    block.liveHadFocus = false;
  }

  // No answer, or an error in its place: the message, and no notice in the corner. The next one
  // is asked for at the block's own pace; a refusal (a block the user no longer gets) stops it
  // until "Try again".
  function failed(event) {
    var block = event.detail.elt;
    if (!isLive(block)) return;
    event.stopImmediatePropagation();
    var status = event.detail.xhr ? event.detail.xhr.status : 0;
    block.liveStopped = status >= 400 && status < 500 && status !== 408 && status !== 429;
    var message = document.getElementById("nv-live-failed");
    if (!message || block.querySelector(":scope > [data-live-failed]")) return;
    block.liveHadFocus = block.contains(document.activeElement);
    block.replaceChildren(message.content.cloneNode(true));
    keepFocus(block);
  }
  document.addEventListener("htmx:responseError", failed);
  document.addEventListener("htmx:sendError", failed);

  // Before HTMX's own listener on the link, which would open the page.
  document.addEventListener("click", function (event) {
    var again = event.target.closest && event.target.closest("[data-live-again]");
    var block = again && again.closest("[data-live]");
    if (!block) return;
    event.preventDefault();
    event.stopPropagation();
    block.liveStopped = false;
    block.focus({ preventScroll: true });
    fetchNow(block);
  }, true);
});

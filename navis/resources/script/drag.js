// Dragging: an entry of a list taken to another place in it by its grip.
NavisParts.push(function drag(nv) {
  "use strict";

  // For the other files.
  nv.drag = drag;

  // How near the window's edge the pointer scrolls the page, and how far at once.
  var EDGE = 72;
  var STEP = 14;

  // Follows the pointer from `event`, pressed on the grip of `item`, until it is let go. Pointer
  // events, so a mouse, a pen and a finger work alike; the others slide out of the way.
  // `options.items` gives the list's entries in their order, `options.rows` says they stand one under
  // another, and `options.end` is told whether the entry came to another place.
  function drag(event, item, options) {
    var list = item.parentElement;
    var from = options.items().indexOf(item);
    var last = event;
    var scrolling = null;
    event.preventDefault();
    nv.hideTooltip();
    item.classList.add("is-dragging");

    // Where the pointer is among the entries as they are laid out, rather than where they are
    // seen: the ones sliding aside are still on their way.
    function pointed(moved) {
      var frame = item.offsetParent;
      var origin = frame.getBoundingClientRect();
      return {
        x: moved.clientX - origin.left - frame.clientLeft + frame.scrollLeft,
        y: moved.clientY - origin.top - frame.clientTop + frame.scrollTop,
      };
    }

    // The other entry under the pointer.
    function entryAt(at, entries) {
      return entries.find(function (entry) {
        return entry !== item
          && at.x >= entry.offsetLeft && at.x < entry.offsetLeft + entry.offsetWidth
          && at.y >= entry.offsetTop && at.y < entry.offsetTop + entry.offsetHeight;
      }) || null;
    }

    // The farthest row whose place the pointer has reached: rows differ in height, so one gives way
    // only once the dragged one would lie under the pointer there.
    function rowAt(at, entries) {
      var own = entries.indexOf(item);
      var above = entries.slice(0, own).find(function (entry) {
        return at.y < entry.offsetTop + item.offsetHeight;
      });
      return above || entries.slice(own + 1).reverse().find(function (entry) {
        return at.y >= entry.offsetTop + entry.offsetHeight - item.offsetHeight;
      }) || null;
    }

    function slide(entries, change) {
      var before = entries.map(function (entry) { return entry.getBoundingClientRect(); });
      change();
      entries.forEach(function (entry, at) {
        var now = entry.getBoundingClientRect();
        var dx = before[at].left - now.left;
        var dy = before[at].top - now.top;
        if (!dx && !dy) return;
        entry.animate([{ transform: "translate(" + dx + "px, " + dy + "px)" }, { transform: "none" }], {
          duration: 150,
          easing: "ease-out",
        });
      });
    }

    function follow() {
      if (!item.isConnected) return;
      var entries = options.items();
      var target = (options.rows ? rowAt : entryAt)(pointed(last), entries);
      if (!target) return;
      var forward = entries.indexOf(target) > entries.indexOf(item);
      slide(entries, function () { list.insertBefore(item, forward ? target.nextSibling : target); });
    }

    // Held near the window's edge, the page scrolls on under the pointer.
    function scroll() {
      scrolling = null;
      var by = last.clientY < EDGE ? -STEP : last.clientY > window.innerHeight - EDGE ? STEP : 0;
      var page = scrollerOf(list);
      var top = page.scrollTop;
      if (by) page.scrollTop = top + by;
      if (page.scrollTop === top) return;
      follow();
      scrolling = requestAnimationFrame(scroll);
    }

    function move(moved) {
      last = moved;
      follow();
      if (options.rows && scrolling === null) scrolling = requestAnimationFrame(scroll);
    }

    function end(ended) {
      // A quick hand may let go before the last move arrives.
      if (ended.type === "pointerup") move(ended);
      if (scrolling !== null) cancelAnimationFrame(scrolling);
      document.removeEventListener("pointermove", move);
      document.removeEventListener("pointerup", end);
      document.removeEventListener("pointercancel", end);
      item.classList.remove("is-dragging");
      options.end(item.isConnected && options.items().indexOf(item) !== from);
    }

    // On the document: moving the entry in the page ends a pointer capture on its grip.
    document.addEventListener("pointermove", move);
    document.addEventListener("pointerup", end);
    document.addEventListener("pointercancel", end);
  }

  // What scrolls `element` up and down: a window's own body, or the page.
  function scrollerOf(element) {
    for (var parent = element.parentElement; parent; parent = parent.parentElement) {
      if (parent.scrollHeight > parent.clientHeight && /auto|scroll/.test(getComputedStyle(parent).overflowY)) return parent;
    }
    return document.scrollingElement;
  }
});

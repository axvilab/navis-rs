// Copy buttons and notifications.
NavisParts.push(function notices(nv) {
  "use strict";

  // For the other files.
  nv.notify = notify;
  nv.announce = announce;

  // Copy buttons: the text in `data-copy`, or the text of the element `data-copy-from`
  // points at. They say what happened in a tooltip and to screen readers, and say so
  // when the browser does not allow copying (pages served over plain HTTP).
  var copyAnnouncer = null;

  function announce(message) {
    if (!copyAnnouncer || !document.contains(copyAnnouncer)) {
      copyAnnouncer = document.createElement("span");
      copyAnnouncer.className = "nv-visually-hidden";
      copyAnnouncer.setAttribute("role", "status");
      copyAnnouncer.setAttribute("aria-live", "polite");
      document.body.appendChild(copyAnnouncer);
    }
    copyAnnouncer.textContent = "";
    setTimeout(function () { copyAnnouncer.textContent = message; }, 30);
  }

  function copyFeedback(button, ok) {
    var message = ok ? button.dataset.copied || "Copied" : button.dataset.copyFailed || "Could not copy";
    var state = ok ? "is-copied" : "is-copy-failed";
    clearTimeout(button.copyTimer);
    button.classList.remove("is-copied", "is-copy-failed");
    button.classList.add(state);
    button.dataset.copyFeedback = message;
    nv.showTooltip({ element: button, text: message, beside: false });
    announce(message);
    button.copyTimer = setTimeout(function () {
      button.classList.remove(state);
      delete button.dataset.copyFeedback;
      nv.hideTooltip();
    }, Number(button.dataset.copiedFor) || 1500);
  }

  document.addEventListener("click", function (event) {
    var button = event.target.closest && event.target.closest("[data-copy], [data-copy-from]");
    if (!button) return;
    var source = button.dataset.copyFrom && document.querySelector(button.dataset.copyFrom);
    var text = source ? source.textContent : button.getAttribute("data-copy");
    if (!navigator.clipboard || text === null) {
      copyFeedback(button, false);
      return;
    }
    navigator.clipboard.writeText(text).then(
      function () { copyFeedback(button, true); },
      function () { copyFeedback(button, false); }
    );
  });

  // Notifications: shown from the JSON the page carries (flashed after a redirect),
  // from `navis:notify` events (an HTMX response's HX-Trigger header), and when a
  // request fails. Each goes away after its duration unless pointed at.
  function notificationArea() {
    return document.querySelector(".nv-notifications");
  }

  function notify(notification) {
    var area = notificationArea();
    if (!area) return null;
    // The area is a popover in the top layer, above any open dialog; shown again so it also
    // lands above a dialog opened after it.
    if (area.showPopover) {
      if (area.matches(":popover-open")) area.hidePopover();
      area.showPopover();
    }
    var item = document.createElement("div");
    item.className = "nv-notification";
    if (notification.status) item.dataset.status = notification.status;
    if (notification.size) item.dataset.size = notification.size;
    // The server sends an icon; a notification made here takes its status's icon from the page.
    var icons = document.getElementById("nv-status-icons");
    var statusIcon = icons && notification.status && icons.content.querySelector('[data-status="' + notification.status + '"]');
    if (notification.icon || statusIcon) {
      var icon = document.createElement("span");
      icon.className = "nv-notification-icon";
      if (notification.icon) icon.innerHTML = notification.icon; // inline SVG made by the server
      else icon.appendChild(statusIcon.firstElementChild.cloneNode(true));
      item.appendChild(icon);
    }
    var text = document.createElement("div");
    text.className = "nv-notification-text";
    var title = document.createElement("p");
    title.className = "nv-notification-title";
    title.textContent = notification.title;
    text.appendChild(title);
    if (notification.body) {
      var body = document.createElement("p");
      body.className = "nv-notification-body";
      body.textContent = notification.body;
      text.appendChild(body);
    }
    // Markdown, as the server drew it.
    if (notification.body_html) {
      var formatted = document.createElement("div");
      formatted.className = "nv-notification-body nv-prose";
      formatted.innerHTML = notification.body_html;
      text.appendChild(formatted);
    }
    // How far the batch it follows is, as the server drew it. Not announced as it changes.
    if (notification.progress) {
      var progress = document.createElement("div");
      progress.className = "nv-notification-progress";
      progress.setAttribute("aria-live", "off");
      progress.innerHTML = notification.progress;
      text.appendChild(progress);
      nv.follow(item, notification.batch);
    }
    // A link the notice leads to.
    if (notification.link && notification.link.url) {
      var link = document.createElement("a");
      link.className = "nv-notification-action";
      link.href = notification.link.url;
      link.textContent = notification.link.label;
      text.appendChild(link);
    }
    // A button that does something.
    if (notification.action) {
      var act = document.createElement("button");
      act.type = "button";
      act.className = "nv-notification-action";
      act.textContent = notification.action.label;
      act.addEventListener("click", function () {
        dismiss(item);
        notification.action.run();
      });
      text.appendChild(act);
    }
    // The notice's own buttons, as the server drew them: links, and buttons of the layout's form
    // that runs an action on a record.
    if (notification.actions) {
      var actions = document.createElement("div");
      actions.className = "nv-notification-actions";
      actions.innerHTML = notification.actions;
      text.appendChild(actions);
      // htmx learns which button was pressed, and so the address to send to, from the button.
      if (window.htmx) window.htmx.process(actions);
    }
    item.appendChild(text);
    var close = document.createElement("button");
    close.type = "button";
    close.className = "nv-notification-close";
    close.setAttribute("aria-label", area.dataset.closeLabel || "Close");
    close.innerHTML = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M18 6 6 18M6 6l12 12" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/></svg>';
    close.addEventListener("click", function () { dismiss(item); });
    item.appendChild(close);
    area.appendChild(item);

    if (notification.duration) {
      var left = notification.duration;
      var started = Date.now();
      var timer = setTimeout(function () { dismiss(item); }, left);
      var waiting = false;
      // It waits while it is pointed at or holds the focus.
      var wait = function () {
        if (waiting) return;
        waiting = true;
        clearTimeout(timer);
        left -= Date.now() - started;
      };
      var goOn = function () {
        if (!waiting || item.matches(":hover") || item.contains(document.activeElement)) return;
        waiting = false;
        started = Date.now();
        timer = setTimeout(function () { dismiss(item); }, Math.max(left, 1000));
      };
      item.addEventListener("mouseenter", wait);
      item.addEventListener("mouseleave", goOn);
      item.addEventListener("focusin", wait);
      item.addEventListener("focusout", function () { setTimeout(goOn, 0); });
    }
    return item;
  }

  function dismiss(item) {
    if (item.dataset.batch) {
      nv.putAway(item);
      return;
    }
    item.classList.add("is-leaving");
    setTimeout(function () { item.remove(); }, 200);
  }

  document.addEventListener("navis:notify", function (event) {
    (event.detail.notifications || []).forEach(notify);
  });

  function failed(texts, status, body) {
    if (!texts) return;
    var text = (status && texts[String(status)]) || texts["default"];
    // The app asked for no notification for this status, and handles it itself.
    if (!text || text.hidden) return;
    notify({ title: text.title, body: body || text.body, status: "danger", duration: 6000,
      icon: '<svg class="nv-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><circle cx="12" cy="12" r="10"/><path d="m15 9-6 6M9 9l6 6"/></svg>' });
  }

  document.addEventListener("htmx:responseError", function (event) {
    var xhr = event.detail.xhr;
    // A form whose page went stale gets a 403 marked by this header; it isn't a refusal, so it
    // gets the general notice, not the one for a 403.
    var stale = xhr.getResponseHeader("X-CSRF-Error") === "token-mismatch";
    // What the user may not do says why, when the policy does.
    var refused = xhr.getResponseHeader("Navis-Refused");
    failed(nv.readJson("nv-error-notifications"), stale ? null : xhr.status, refused && JSON.parse(refused));
  });

  document.addEventListener("htmx:sendError", function () {
    var texts = nv.readJson("nv-error-notifications");
    if (texts) failed({ "default": texts.offline }, null);
  });

  // A button with `data-notify` shows the notification its JSON describes.
  document.addEventListener("click", function (event) {
    var button = event.target.closest && event.target.closest("[data-notify]");
    if (!button) return;
    try {
      notify(JSON.parse(button.dataset.notify));
    } catch (error) {
      // Not JSON: nothing to show.
    }
  });
});

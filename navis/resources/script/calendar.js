// Calendars for dates and times.
NavisParts.push(function calendar(nv) {
  "use strict";

  // For the other files.
  nv.setUpCalendars = setUpCalendars;

  // Calendars: a date, time or date-time box marked `data-calendar` stays the browser's own box,
  // which takes typing; the button beside it, shown once the library (Vanilla Calendar Pro) is
  // loaded, opens a calendar in a popup that writes the value back as the box takes it and fires
  // `input` and `change`. A filter's range of dates picks both its boxes at once. Month and day
  // names come from the browser's Intl in the page's language, the week starts on the day the
  // server says, and "today" and "now" are the panel's clock.
  var calendar = null;

  // The boxes with a calendar in `root` (the whole page by default) that aren't ready yet.
  function setUpCalendars(root) {
    if (calendar && !calendar.popup.isConnected) closeCalendar(false);
    var inputs = nv.within(root || document, "input[data-calendar]:not([data-calendar-ready])");
    if (!inputs.length) return;
    nv.loadLibrary(inputs[0].dataset.script, "VanillaCalendarPro").then(function () {
      inputs.forEach(function (input) {
        input.setAttribute("data-calendar-ready", "");
        var box = input.closest(".nv-control");
        var button = box && box.querySelector("[data-calendar-open]");
        if (button) button.hidden = false;
        if (input.type === "date" || input.type === "datetime-local") showInPanelFormat(input);
      });
    }).catch(function () {});
  }
  document.addEventListener("htmx:afterSettle", function (event) {
    if (!nv.isPageSwap(event)) setUpCalendars(event.detail.elt || document);
  });

  // A date or date-time box shows and takes the date in the panel's language (31.12.2026 in
  // Ukrainian, 12/31/2026 in American English) rather than the browser's: a text box in its
  // place, labelled as it was, while the browser's own box, out of sight, keeps the value it
  // sends (2026-12-31T14:30) and the calendar writes to.
  function dateParts(lang, withTime, when) {
    var options = { year: "numeric", month: "2-digit", day: "2-digit", timeZone: "UTC" };
    if (withTime) {
      options.hour = "2-digit";
      options.minute = "2-digit";
      options.hour12 = twelveHours(lang);
    }
    return new Intl.DateTimeFormat(lang, options).formatToParts(when);
  }
  function datePattern(lang, withTime) {
    var names = null;
    try {
      names = new Intl.DisplayNames(lang, { type: "dateTimeField" });
    } catch (error) {
      names = null;
    }
    var sample = new Date(Date.UTC(2026, 11, 31, 14, 30));
    var counts = { day: 2, month: 2, year: 4, hour: 2, minute: 2 };
    return dateParts(lang, withTime, sample).map(function (part) {
      if (part.type === "literal" || part.type === "dayPeriod") return part.value;
      // The field's name's first letter, as "dd.mm.yyyy" reads; a script without letter
      // cases shows the sample's digits instead.
      var letter = names ? (names.of(part.type) || "").charAt(0).toLowerCase() : "";
      if (!letter || letter === letter.toUpperCase()) return part.value;
      return letter.repeat(counts[part.type] || 2);
    }).join("");
  }
  function formatDate(lang, withTime, value) {
    var found = /^(\d{4})-(\d{2})-(\d{2})(?:T(\d{2}):(\d{2}))?/.exec(value);
    if (!found) return "";
    var when = new Date(Date.UTC(Number(found[1]), Number(found[2]) - 1, Number(found[3]),
      Number(found[4] || 0), Number(found[5] || 0)));
    return dateParts(lang, withTime, when).map(function (part) { return part.value; }).join("");
  }
  // What was typed, read in the order the language writes a date; "" when it isn't one.
  function parseDate(lang, withTime, text) {
    var numbers = text.match(/\d+/g) || [];
    var order = dateParts(lang, withTime, new Date(Date.UTC(2026, 11, 31, 14, 30))).filter(function (part) {
      return ["day", "month", "year", "hour", "minute"].indexOf(part.type) >= 0;
    });
    if (numbers.length !== order.length) return "";
    var got = {};
    order.forEach(function (part, at) { got[part.type] = Number(numbers[at]); });
    if (withTime && twelveHours(lang)) {
      var evening = dateParts(lang, true, new Date(Date.UTC(2026, 0, 1, 15))).find(function (part) {
        return part.type === "dayPeriod";
      });
      var pm = evening && text.toLowerCase().indexOf(evening.value.toLowerCase()) >= 0;
      if (got.hour === 12) got.hour = 0;
      if (pm) got.hour += 12;
    }
    var check = new Date(Date.UTC(got.year, got.month - 1, got.day));
    if (got.year < 1000 || check.getUTCMonth() !== got.month - 1 || check.getUTCDate() !== got.day) return "";
    var pad = function (number, size) { return String(number).padStart(size, "0"); };
    var day = pad(got.year, 4) + "-" + pad(got.month, 2) + "-" + pad(got.day, 2);
    if (!withTime) return day;
    if (!(got.hour >= 0 && got.hour < 24 && got.minute >= 0 && got.minute < 60)) return "";
    return day + "T" + pad(got.hour, 2) + ":" + pad(got.minute, 2);
  }
  function showInPanelFormat(input) {
    var lang = document.documentElement.lang || "en";
    var withTime = input.type === "datetime-local";
    var shown = document.createElement("input");
    shown.type = "text";
    shown.className = input.className;
    shown.autocomplete = "off";
    shown.inputMode = "numeric";
    shown.placeholder = datePattern(lang, withTime);
    shown.value = formatDate(lang, withTime, input.value);
    shown.disabled = input.disabled;
    shown.readOnly = input.readOnly;
    shown.required = input.required;
    ["aria-describedby", "aria-invalid", "aria-label"].forEach(function (name) {
      if (input.hasAttribute(name)) shown.setAttribute(name, input.getAttribute(name));
    });
    // The label names the box the user types in.
    if (input.id) {
      shown.id = input.id;
      input.id = input.id + "-value";
    }
    input.required = false;
    input.tabIndex = -1;
    input.setAttribute("aria-hidden", "true");
    input.classList.add("nv-visually-hidden");
    input.parentNode.insertBefore(shown, input);
    // A text that isn't a date is sent as typed, so the server says what's wrong with it
    // rather than the field going empty.
    // The name is read each time: a row's fields are numbered again as rows move.
    var sendTyped = function (typed) {
      var name = input.name || shown.name;
      if (typed) {
        shown.name = name;
        input.removeAttribute("name");
      } else {
        shown.removeAttribute("name");
        input.name = name;
      }
    };
    input.addEventListener("change", function () {
      sendTyped(false);
      shown.value = formatDate(lang, withTime, input.value);
    });
    shown.addEventListener("change", function () {
      var typed = shown.value.trim();
      var value = typed ? parseDate(lang, withTime, typed) : "";
      setValue(input, value);
      sendTyped(Boolean(typed && !value));
      if (value) shown.value = formatDate(lang, withTime, value);
    });
  }

  // The panel's date and time now, in its time zone.
  function nowOn(zone) {
    var parts = {};
    try {
      new Intl.DateTimeFormat("en-GB", {
        timeZone: zone || undefined, year: "numeric", month: "2-digit", day: "2-digit",
        hour: "2-digit", minute: "2-digit", hourCycle: "h23",
      }).formatToParts(new Date()).forEach(function (part) { parts[part.type] = part.value; });
    } catch (error) {
      return nowOn(null);
    }
    return { date: parts.year + "-" + parts.month + "-" + parts.day, time: parts.hour + ":" + parts.minute };
  }

  // Whether the language reads the clock in twelve hours.
  function twelveHours(lang) {
    try {
      var cycle = new Intl.DateTimeFormat(lang, { hour: "numeric" }).resolvedOptions().hourCycle;
      return cycle === "h12" || cycle === "h11";
    } catch (error) {
      return false;
    }
  }

  // "15:05" as the calendar's twelve-hour clock writes it, "03:05 PM", and back.
  function toTwelve(time) {
    var hours = Number(time.slice(0, 2));
    var keeping = hours >= 12 ? "PM" : "AM";
    var shown = hours % 12 === 0 ? 12 : hours % 12;
    return String(shown).padStart(2, "0") + ":" + time.slice(3, 5) + " " + keeping;
  }
  function calendarTime(context, twelve) {
    var hours = Number(context.selectedHours);
    if (twelve) {
      if (context.selectedKeeping === "PM" && hours < 12) hours += 12;
      if (context.selectedKeeping === "AM" && hours === 12) hours = 0;
    }
    return String(hours).padStart(2, "0") + ":" + String(context.selectedMinutes).padStart(2, "0");
  }

  // The boxes a calendar fills: one, or a range's two in order.
  function calendarInputs(opener) {
    var input = opener.closest(".nv-control").querySelector("input[data-calendar]");
    var range = input.dataset.calendarRange;
    if (!range) return [input];
    var ends = (input.form || document).querySelectorAll('input[data-calendar-range="' + range + '"]');
    var from = Array.prototype.find.call(ends, function (end) { return end.dataset.calendarEnd === "from"; });
    var to = Array.prototype.find.call(ends, function (end) { return end.dataset.calendarEnd === "to"; });
    return [from || input, to || input];
  }

  function setValue(input, value) {
    if (input.value === value) return;
    input.value = value;
    input.dispatchEvent(new Event("input", { bubbles: true }));
    input.dispatchEvent(new Event("change", { bubbles: true }));
  }

  // The popup hangs under the box whose button opened it, fixed to the window, or above it
  // when there is more room there.
  function placeCalendar() {
    if (!calendar) return;
    var popup = calendar.popup;
    var box = calendar.opener.closest(".nv-control").getBoundingClientRect();
    var width = document.documentElement.clientWidth;
    var below = window.innerHeight - box.bottom;
    var above = below < popup.offsetHeight + 12 && box.top > below;
    var left = Math.max(8, Math.min(box.right - popup.offsetWidth, width - popup.offsetWidth - 8));
    if (box.left + popup.offsetWidth <= width - 8) left = box.left;
    popup.style.left = "0px";
    popup.style.top = "0px";
    var origin = popup.getBoundingClientRect();
    popup.style.left = left - origin.left + "px";
    popup.style.top = (above ? box.top - popup.offsetHeight - 4 : box.bottom + 4) - origin.top + "px";
  }

  function closeCalendar(focusOpener) {
    if (!calendar) return;
    var was = calendar;
    calendar = null;
    was.calendar.destroy();
    was.popup.remove();
    was.opener.setAttribute("aria-expanded", "false");
    if (focusOpener && document.contains(was.opener)) was.opener.focus();
  }

  // The day button to start from: the one picked, else today, else the month's first.
  function focusDay(popup) {
    var day = popup.querySelector("[data-vc-date-selected] [data-vc-date-btn]") ||
      popup.querySelector("[data-vc-date-today] [data-vc-date-btn]") ||
      popup.querySelector("[data-vc-date-month='current'] [data-vc-date-btn]") ||
      popup.querySelector("input, button");
    if (day) day.focus();
  }

  function openCalendar(opener) {
    var inputs = calendarInputs(opener);
    var input = inputs[0];
    var kind = input.dataset.calendarRange ? "range" : input.type;
    var lang = document.documentElement.lang || "en";
    var texts = nv.readJson("nv-calendar-texts") || {};
    var withTime = kind === "time" || kind === "datetime-local";
    var twelve = withTime && twelveHours(lang);
    var now = nowOn(input.dataset.timeZone);
    var day = function (value) { return /^\d{4}-\d{2}-\d{2}/.test(value) ? value.slice(0, 10) : ""; };
    var time = function (value) {
      var found = /(\d{2}:\d{2})/.exec(kind === "time" ? value : value.slice(11));
      return found ? found[1] : "";
    };

    var popup = document.createElement("div");
    popup.className = "nv-calendar";
    popup.setAttribute("role", "dialog");
    popup.setAttribute("aria-label", opener.getAttribute("aria-label") || "");
    var holder = document.createElement("div");
    popup.appendChild(holder);
    var foot = document.createElement("div");
    foot.className = "nv-calendar-foot";
    [[withTime ? texts.now : texts.today, "today"], [texts.clear, "clear"]].forEach(function (button) {
      var element = document.createElement("button");
      element.type = "button";
      element.className = "nv-calendar-button";
      element.textContent = button[0] || "";
      element.dataset.calendarDo = button[1];
      foot.appendChild(element);
    });
    popup.appendChild(foot);
    (input.form || document.body).appendChild(popup);

    var write = function (self) {
      var context = self.context;
      var dates = context.selectedDates.slice().sort();
      if (kind === "range") {
        if (dates.length < 2) return;
        setValue(inputs[0], dates[0]);
        setValue(inputs[1], dates[dates.length - 1]);
        closeCalendar(true);
      } else if (kind === "date") {
        setValue(input, dates[0] || "");
        closeCalendar(true);
      } else if (kind === "time") {
        setValue(input, calendarTime(context, twelve));
      } else {
        setValue(input, dates[0] ? dates[0] + "T" + calendarTime(context, twelve) : "");
      }
    };
    var options = {
      locale: lang,
      firstWeekday: Number(input.dataset.firstDay || 1),
      dateToday: now.date,
      labels: texts,
      selectionDatesMode: kind === "time" ? false : kind === "range" ? "multiple-ranged" : "single",
      selectionTimeMode: withTime ? (twelve ? 12 : 24) : false,
      enableJumpToSelectedDate: true,
      // A click on the day already picked keeps it; "Clear" empties the box.
      enableDateToggle: kind === "range",
      onClickDate: write,
      onChangeTime: function (self) {
        if (kind === "time" || self.context.selectedDates.length) write(self);
      },
    };
    if (kind === "time") options.layouts = { default: "<#ControlTime />" };
    var dates = inputs.map(function (end) { return day(end.value); }).filter(Boolean);
    if (kind === "range" && dates.length === 2) options.selectedDates = [dates[0] + ":" + dates[1]];
    else if (dates.length) options.selectedDates = [dates[0]];
    var shown = dates[0] || now.date;
    options.selectedMonth = Number(shown.slice(5, 7)) - 1;
    options.selectedYear = Number(shown.slice(0, 4));
    if (withTime) {
      var picked = time(input.value) || now.time;
      options.selectedTime = twelve ? toTwelve(picked) : picked;
    }
    var instance = new window.VanillaCalendarPro.Calendar(holder, options);
    instance.init();
    calendar = { popup: popup, calendar: instance, opener: opener, inputs: inputs, kind: kind, now: now, twelve: twelve };
    opener.setAttribute("aria-expanded", "true");
    placeCalendar();
    focusDay(popup);
  }

  document.addEventListener("click", function (event) {
    var opener = event.target.closest && event.target.closest("[data-calendar-open]");
    if (opener) {
      event.preventDefault();
      var again = calendar && calendar.opener === opener;
      closeCalendar(false);
      if (!again) openCalendar(opener);
      return;
    }
    var action = calendar && event.target.closest && event.target.closest("[data-calendar-do]");
    if (action && calendar.popup.contains(action)) {
      var inputs = calendar.inputs;
      if (action.dataset.calendarDo === "clear") {
        inputs.forEach(function (input) { setValue(input, ""); });
      } else if (calendar.kind === "time") {
        setValue(inputs[0], calendar.now.time);
      } else if (calendar.kind === "datetime-local") {
        setValue(inputs[0], calendar.now.date + "T" + calendar.now.time);
      } else {
        inputs.forEach(function (input) { setValue(input, calendar.now.date); });
      }
      closeCalendar(true);
    }
  });
  // A press outside the popup and its button closes it.
  document.addEventListener("pointerdown", function (event) {
    if (!calendar || calendar.popup.contains(event.target) || calendar.opener.contains(event.target)) return;
    closeCalendar(false);
  });
  // The keys: the library's arrows between days, months and years; PageUp and PageDown for the
  // month before and after, Home and End for the month's first and last day, Escape to close.
  document.addEventListener("keydown", function (event) {
    if (!calendar || !calendar.popup.contains(event.target)) return;
    var popup = calendar.popup;
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      closeCalendar(true);
      return;
    }
    if (!event.target.matches("[data-vc-date-btn]")) return;
    var days = function () {
      return Array.prototype.slice.call(popup.querySelectorAll("[data-vc-date-month='current'] [data-vc-date-btn]"));
    };
    if (event.key === "PageUp" || event.key === "PageDown") {
      event.preventDefault();
      var at = days().indexOf(event.target);
      var arrow = popup.querySelector('[data-vc-arrow="' + (event.key === "PageUp" ? "prev" : "next") + '"]');
      if (!arrow) return;
      arrow.click();
      var after = days();
      var target = after[Math.min(Math.max(at, 0), after.length - 1)];
      if (target) target.focus();
    } else if (event.key === "Home" || event.key === "End") {
      event.preventDefault();
      var all = days();
      var edge = event.key === "Home" ? all[0] : all[all.length - 1];
      if (edge) edge.focus();
    }
  }, true);
  // Leaving the popup with the keyboard closes it.
  document.addEventListener("focusout", function (event) {
    if (!calendar || !calendar.popup.contains(event.target)) return;
    var next = event.relatedTarget;
    if (next && !calendar.popup.contains(next) && next !== calendar.opener) closeCalendar(false);
  });
  ["scroll", "resize"].forEach(function (type) {
    window.addEventListener(type, function (event) {
      if (calendar && !calendar.popup.contains(event.target)) placeCalendar();
    }, { passive: true, capture: true });
  });
});

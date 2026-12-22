// Small fields: tags, rows, fields shown by another's value, one-time codes, passwords, growing text.
NavisParts.push(function fields(nv) {
  "use strict";

  // For the other files.
  nv.autosize = autosize;
  nv.sentValue = sentValue;
  nv.followConditions = followConditions;
  nv.dropBlankRows = dropBlankRows;
  nv.isBlankRow = isBlankRow;

  // Words added one by one: Enter or a separator of the field turns what was typed into a chip, Backspace in the
  // empty box takes the last one back, and pasted words between separators or lines each become
  // one. A word already there blinks instead of coming twice.
  function addTag(box, text) {
    var value = text.trim();
    if (!value) return;
    var same = Array.prototype.find.call(box.querySelectorAll("[data-tag] input"), function (input) {
      return input.value === value;
    });
    if (same) {
      var chip = same.closest("[data-tag]");
      chip.classList.remove("is-again");
      void chip.offsetWidth;
      chip.classList.add("is-again");
      return;
    }
    var chip = box.querySelector("[data-tags-template]").content.firstElementChild.cloneNode(true);
    chip.querySelector(".nv-tag-text").textContent = value;
    chip.querySelector("input").value = value;
    var label = box.querySelector("[data-tags-input]").dataset.removeLabel || "";
    chip.querySelector("[data-tags-remove]").setAttribute("aria-label", label.replace("{name}", value));
    box.querySelector("[data-tags-list]").appendChild(chip);
  }
  // Splits at the field's separators and at lines, but not inside brackets: with a comma,
  // `lock("report", 120)` is one word. The last item is what is still being typed.
  function wordsIn(box, text) {
    var separators = JSON.parse(box.dataset.tags);
    var words = [""];
    var depth = 0;
    for (var at = 0; at < text.length; at++) {
      var letter = text[at];
      var separator = letter === "\n" ? letter : !depth && separators.find(function (separator) {
        return text.startsWith(separator, at);
      });
      if (separator) {
        words.push("");
        depth = 0;
        at += separator.length - 1;
        continue;
      }
      if ("([{".indexOf(letter) !== -1) depth++;
      if (")]}".indexOf(letter) !== -1 && depth) depth--;
      words[words.length - 1] += letter;
    }
    return words;
  }
  document.addEventListener("input", function (event) {
    var input = event.target;
    if (event.isComposing || !input.matches || !input.matches("[data-tags-input]")) return;
    var box = input.closest("[data-tags]");
    var words = wordsIn(box, input.value);
    if (words.length < 2) return;
    input.value = words.pop();
    words.forEach(function (word) { addTag(box, word); });
  });
  document.addEventListener("keydown", function (event) {
    var input = event.target;
    if (event.isComposing || !input.matches || !input.matches("[data-tags-input]")) return;
    var box = input.closest("[data-tags]");
    var tab = event.key === "Tab" && !event.shiftKey && input.value.trim() !== ""
      && JSON.parse(box.dataset.tags).indexOf("\t") !== -1;
    if (event.key === "Enter" || tab) {
      event.preventDefault();
      addTag(box, input.value);
      input.value = "";
      input.dispatchEvent(new Event("input", { bubbles: true }));
    } else if (event.key === "Backspace" && input.value === "") {
      var chips = box.querySelectorAll("[data-tag]");
      if (!chips.length) return;
      event.preventDefault();
      input.value = chips[chips.length - 1].querySelector("input").value;
      chips[chips.length - 1].remove();
    }
  });
  // The typing box carries the field's name so that, without the script, it adds one more word.
  // With the script its words are chips, and the box left empty is no word: it isn't sent.
  document.addEventListener("formdata", function (event) {
    event.target.querySelectorAll("[data-tags-input]").forEach(function (input) {
      if (!input.name || input.value.trim() !== "") return;
      var kept = event.formData.getAll(input.name).filter(function (value) {
        return typeof value !== "string" || value.trim() !== "";
      });
      event.formData.delete(input.name);
      kept.forEach(function (value) { event.formData.append(input.name, value); });
    });
  }, true);
  document.addEventListener("paste", function (event) {
    var input = event.target;
    if (!input.matches || !input.matches("[data-tags-input]")) return;
    var text = (event.clipboardData || window.clipboardData).getData("text");
    if (wordsIn(input.closest("[data-tags]"), text).length < 2) return;
    event.preventDefault();
    var box = input.closest("[data-tags]");
    wordsIn(box, text).forEach(function (word) { addTag(box, word); });
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });
  document.addEventListener("click", function (event) {
    var remove = event.target.closest && event.target.closest("[data-tags-remove]");
    if (remove) {
      var box = remove.closest("[data-tags]");
      remove.closest("[data-tag]").remove();
      box.querySelector("[data-tags-input]").focus();
      box.dispatchEvent(new Event("input", { bubbles: true }));
      return;
    }
    // A click anywhere in the box is a click in its text box.
    var tags = event.target.closest && event.target.closest("[data-tags]");
    if (tags && event.target === tags) tags.querySelector("[data-tags-input]").focus();
  });

  // Rows: added from the template, removed, moved up and down. Their fields are numbered again
  // after each change, `parts[0][name]` for the first row, so the form sends them in the order
  // shown.
  function renumberRows(box) {
    var name = box.dataset.repeatName;
    var id = box.dataset.repeatId;
    box.querySelectorAll("[data-repeat-list] > [data-repeat-row]").forEach(function (row, index) {
      row.querySelectorAll("[name]").forEach(function (input) {
        input.name = input.name.replace(/^[^\[]+\[[^\]]*\]/, name + "[" + index + "]");
      });
      ["id", "for", "aria-describedby", "aria-labelledby", "aria-controls", "aria-activedescendant"].forEach(function (attribute) {
        row.querySelectorAll("[" + attribute + "]").forEach(function (element) {
          var value = element.getAttribute(attribute);
          if (value.indexOf(id + "-") !== 0) return;
          var rest = value.slice(id.length + 1);
          element.setAttribute(attribute, id + "-" + index + rest.slice(rest.indexOf("-")));
        });
      });
      // A list with search names the options it draws later after its select.
      row.querySelectorAll("select").forEach(function (select) {
        if (select.tomselect) select.tomselect.inputId = select.id;
      });
    });
  }
  function isBlankRow(row) {
    return Array.prototype.every.call(row.querySelectorAll("[name]"), function (control) {
      return control.type === "checkbox" || control.type === "submit" || (control.type === "hidden" && control.value === "0") || !control.value.trim();
    });
  }
  // Rows nobody filled in go, as the server leaves them out: what is wrong with the second row
  // it got is then about the second row here.
  function dropBlankRows(form) {
    form.querySelectorAll("[data-repeat]").forEach(function (box) {
      var blank = Array.prototype.filter.call(box.querySelectorAll("[data-repeat-list] > [data-repeat-row]"), isBlankRow);
      if (!blank.length) return;
      blank.forEach(function (row) { row.remove(); });
      renumberRows(box);
      limitRows(box);
    });
  }
  // No row is added once there are as many as the form takes, and the button says so.
  function limitRows(box) {
    var most = parseInt(box.dataset.repeatMost, 10);
    var add = box.querySelector("[data-repeat-add]");
    if (!most || !add) return;
    var full = box.querySelectorAll("[data-repeat-list] > [data-repeat-row]").length >= most;
    if (full) {
      add.setAttribute("aria-disabled", "true");
      add.setAttribute("data-tooltip", box.dataset.repeatFull);
    } else {
      add.removeAttribute("aria-disabled");
      add.removeAttribute("data-tooltip");
    }
  }
  function limitAllRows() { document.querySelectorAll("[data-repeat-most]").forEach(limitRows); }
  document.addEventListener("htmx:afterSettle", limitAllRows);
  limitAllRows();
  document.addEventListener("click", function (event) {
    var button = event.target.closest && event.target.closest("[data-repeat-add], [data-repeat-remove], [data-repeat-up], [data-repeat-down]");
    if (!button) return;
    var box = button.closest("[data-repeat]");
    var list = box.querySelector("[data-repeat-list]");
    var row = button.closest("[data-repeat-row]");
    if (button.matches("[aria-disabled=true]")) {
      nv.announce(box.dataset.repeatFull);
      return;
    }
    if (button.matches("[data-repeat-add]")) {
      row = box.querySelector("[data-repeat-template]").content.firstElementChild.cloneNode(true);
      row.classList.add("is-new");
      list.appendChild(row);
      renumberRows(box);
      limitRows(box);
      var first = row.querySelector("input:not([type=hidden]), select");
      if (first) first.focus();
      nv.setUpSelects(row);
      nv.setUpCalendars(row);
      nv.announce(box.dataset.repeatAdded);
    } else if (button.matches("[data-repeat-remove]")) {
      var next = row.nextElementSibling || row.previousElementSibling;
      row.remove();
      nv.dropDetached();
      renumberRows(box);
      var focus = next && next.querySelector("[data-repeat-remove]");
      limitRows(box);
      (focus || box.querySelector("[data-repeat-add]") || box).focus();
      nv.announce(box.dataset.repeatRemoved);
    } else if (button.matches("[data-repeat-up]") && row.previousElementSibling) {
      list.insertBefore(row, row.previousElementSibling);
      renumberRows(box);
      button.focus();
    } else if (button.matches("[data-repeat-down]") && row.nextElementSibling) {
      list.insertBefore(row.nextElementSibling, row);
      renumberRows(box);
      button.focus();
    }
    box.dispatchEvent(new Event("input", { bubbles: true }));
  });

  // Fields shown only while another field holds some value follow that field as it changes.
  // A hidden field's controls are switched off, so the form doesn't send them.
  function sentValue(form, name) {
    var value = "";
    form.querySelectorAll("[name]").forEach(function (control) {
      if (control.name !== name || control.disabled) return;
      if (control.type === "checkbox" || control.type === "radio") {
        if (control.checked) value = control.value;
      } else {
        value = control.value;
      }
    });
    return value;
  }
  // A hidden field holds nothing for a field that waits for it, wherever each stands in the
  // form: followed until nothing changes, as the server reads it.
  function followConditions(form) {
    var rounds = form.querySelectorAll("[data-visible-when]").length;
    while (rounds-- > 0 && followOnce(form));
  }
  function followOnce(form) {
    var changed = false;
    form.querySelectorAll("[data-visible-when]").forEach(function (item) {
      var values = JSON.parse(item.dataset.visibleValues || "[]");
      var shown = values.indexOf(sentValue(form, item.dataset.visibleWhen)) !== -1;
      if (shown && item.hidden) {
        item.classList.remove("is-appearing");
        void item.offsetWidth;
        item.classList.add("is-appearing");
      }
      if (item.hidden === shown) changed = true;
      item.hidden = !shown;
      item.querySelectorAll("input, select, textarea, button").forEach(function (control) {
        if (!shown && !control.disabled) {
          control.disabled = true;
          control.dataset.hiddenOff = "";
        } else if (shown && control.hasAttribute("data-hidden-off")) {
          control.disabled = false;
          delete control.dataset.hiddenOff;
        }
        // A select with search follows its select.
        if (control.tomselect) {
          if (control.disabled) control.tomselect.disable();
          else control.tomselect.enable();
        }
      });
    });
    return changed;
  }
  function followAllConditions() {
    document.querySelectorAll("form").forEach(function (form) {
      if (form.querySelector("[data-visible-when]")) followConditions(form);
    });
  }
  ["input", "change"].forEach(function (type) {
    document.addEventListener(type, function (event) {
      var form = event.target.closest && event.target.closest("form");
      if (form && form.querySelector("[data-visible-when]")) followConditions(form);
    });
  });
  document.addEventListener("htmx:afterSettle", followAllConditions);
  followAllConditions();

  // One-time codes: a digit per box, the focus moves on and back, a paste fills every
  // box, and the hidden field carries the whole code.
  function otpBoxes(box) {
    return Array.prototype.slice.call(box.closest("[data-otp]").querySelectorAll("[data-otp-box]"));
  }

  function otpSync(group) {
    var code = Array.prototype.map.call(group.querySelectorAll("[data-otp-box]"), function (box) { return box.value; }).join("");
    group.querySelector("[data-otp-value]").value = code;
  }

  document.addEventListener("input", function (event) {
    var box = event.target.closest && event.target.closest("[data-otp-box]");
    if (!box) return;
    box.value = box.value.replace(/\D/g, "").slice(-1);
    var boxes = otpBoxes(box);
    if (box.value && boxes.indexOf(box) < boxes.length - 1) boxes[boxes.indexOf(box) + 1].focus();
    otpSync(box.closest("[data-otp]"));
  });

  document.addEventListener("keydown", function (event) {
    var box = event.target.closest && event.target.closest("[data-otp-box]");
    if (!box) return;
    var boxes = otpBoxes(box);
    var index = boxes.indexOf(box);
    if (event.key === "Backspace" && !box.value && index > 0) {
      event.preventDefault();
      boxes[index - 1].value = "";
      boxes[index - 1].focus();
      otpSync(box.closest("[data-otp]"));
    } else if (event.key === "ArrowLeft" && index > 0) {
      boxes[index - 1].focus();
    } else if (event.key === "ArrowRight" && index < boxes.length - 1) {
      boxes[index + 1].focus();
    }
  });

  document.addEventListener("paste", function (event) {
    var box = event.target.closest && event.target.closest("[data-otp-box]");
    if (!box) return;
    var digits = (event.clipboardData.getData("text") || "").replace(/\D/g, "");
    if (!digits) return;
    event.preventDefault();
    var boxes = otpBoxes(box);
    boxes.forEach(function (each, index) { each.value = digits.charAt(index) || ""; });
    boxes[Math.min(digits.length, boxes.length) - 1].focus();
    otpSync(box.closest("[data-otp]"));
  });

  // The eye button beside a password shows it as text and back.
  document.addEventListener("click", function (event) {
    var toggle = event.target.closest && event.target.closest("[data-password-toggle]");
    if (!toggle) return;
    var field = document.getElementById(toggle.getAttribute("aria-controls"));
    if (!field) return;
    var shown = field.type === "password";
    field.type = shown ? "text" : "password";
    toggle.setAttribute("aria-pressed", String(shown));
  });

  // Text areas that grow with what is typed.
  function autosize(area) {
    // Hidden, as in a dialog not open yet, it measures nothing; its rows stand until it shows.
    if (!area.getClientRects().length) return;
    area.style.height = "auto";
    area.style.height = area.scrollHeight + "px";
  }
  document.addEventListener("input", function (event) {
    if (event.target.matches && event.target.matches("textarea[data-autosize]")) autosize(event.target);
  });
});

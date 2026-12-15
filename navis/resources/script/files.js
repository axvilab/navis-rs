// File fields.
NavisParts.push(function files(nv) {
  "use strict";

  // File fields: a chosen or dropped file shows as a row with its picture or kind, its name and
  // size, and can be taken back; a stored file can be marked to be removed on save, and kept again.
  function fileSize(bytes) {
    var lang = document.documentElement.lang || "en";
    var units = [["gigabyte", 1e9], ["megabyte", 1e6], ["kilobyte", 1e3]];
    for (var i = 0; i < units.length; i++) {
      if (bytes >= units[i][1]) {
        return new Intl.NumberFormat(lang, { style: "unit", unit: units[i][0], maximumFractionDigits: 1 }).format(bytes / units[i][1]);
      }
    }
    return new Intl.NumberFormat(lang, { style: "unit", unit: "byte", unitDisplay: "long" }).format(bytes);
  }
  // A field of several files keeps what was chosen so far: choosing or dropping more adds to it,
  // and each can be taken back. The input always holds the whole list.
  function chooseFiles(box, files, adding) {
    var input = box.querySelector("[data-upload-input]");
    var chosen = adding ? (box.chosenFiles || []).slice() : [];
    Array.prototype.forEach.call(files, function (file) {
      var again = chosen.some(function (other) {
        return other.name === file.name && other.size === file.size && other.lastModified === file.lastModified;
      });
      if (!again) chosen.push(file);
    });
    var transfer = new DataTransfer();
    chosen.forEach(function (file) { transfer.items.add(file); });
    input.files = transfer.files;
    box.chosenFiles = chosen;
    var list = box.querySelector("[data-upload-chosen-list]");
    list.querySelectorAll("img[src]").forEach(function (image) { URL.revokeObjectURL(image.src); });
    list.textContent = "";
    chosen.forEach(function (file, index) {
      var row = box.querySelector("[data-upload-chosen-template]").content.firstElementChild.cloneNode(true);
      row.querySelector("[data-upload-name]").textContent = file.name;
      row.querySelector("[data-upload-size]").textContent = fileSize(file.size);
      row.querySelector("[data-upload-unchoose]").dataset.index = String(index);
      var picture = /^image\/(png|jpeg|gif|webp|avif)$/.test(file.type);
      var preview = row.querySelector("[data-upload-preview]");
      preview.hidden = !picture;
      row.querySelector("[data-upload-doc]").hidden = picture;
      if (picture) preview.src = URL.createObjectURL(file);
      else row.querySelector("[data-upload-ext]").textContent = (file.name.split(".").pop() || "").toUpperCase().slice(0, 4);
      list.appendChild(row);
    });
  }
  document.addEventListener("click", function (event) {
    var button = event.target.closest && event.target.closest("[data-upload-unchoose]");
    if (!button) return;
    var box = button.closest("[data-upload]");
    var rest = (box.chosenFiles || []).filter(function (_, index) { return String(index) !== button.dataset.index; });
    chooseFiles(box, rest, false);
    box.querySelector("[data-upload-input]").focus();
  });
  function showChosenFile(box) {
    if (box.matches("[data-upload-many]")) {
      chooseFiles(box, box.querySelector("[data-upload-input]").files, false);
      return;
    }
    var input = box.querySelector("[data-upload-input]");
    var chosen = box.querySelector("[data-upload-chosen]");
    var current = box.querySelector("[data-upload-current]");
    var preview = chosen.querySelector("[data-upload-preview]");
    var file = input.files && input.files[0];
    if (preview.getAttribute("src")) {
      URL.revokeObjectURL(preview.src);
      preview.removeAttribute("src");
    }
    chosen.hidden = !file;
    box.querySelector("[data-upload-drop]").hidden = Boolean(file);
    if (current) current.hidden = Boolean(file);
    if (!file) return;
    chosen.querySelector("[data-upload-name]").textContent = file.name;
    chosen.querySelector("[data-upload-size]").textContent = fileSize(file.size);
    var picture = /^image\/(png|jpeg|gif|webp|avif)$/.test(file.type);
    preview.hidden = !picture;
    chosen.querySelector("[data-upload-doc]").hidden = picture;
    if (picture) preview.src = URL.createObjectURL(file);
    else chosen.querySelector("[data-upload-ext]").textContent = (file.name.split(".").pop() || "").toUpperCase().slice(0, 4);
  }
  document.addEventListener("change", function (event) {
    var target = event.target;
    if (!target.matches) return;
    if (target.matches("[data-upload-input]")) {
      var box = target.closest("[data-upload]");
      if (box.matches("[data-upload-many]")) chooseFiles(box, target.files, true);
      else showChosenFile(box);
    }
    if (target.matches("[data-upload-remove]")) {
      var row = target.closest("[data-upload-current]");
      row.classList.toggle("is-removed", target.checked);
      row.querySelector("[data-upload-removed-note]").hidden = !target.checked;
      row.querySelector("[data-upload-remove-label]").hidden = target.checked;
      row.querySelector("[data-upload-keep-label]").hidden = !target.checked;
    }
  });
  document.addEventListener("click", function (event) {
    var clear = event.target.closest && event.target.closest("[data-upload-clear]");
    if (!clear) return;
    var box = clear.closest("[data-upload]");
    var input = box.querySelector("[data-upload-input]");
    input.value = "";
    showChosenFile(box);
    input.focus();
  });
  ["dragenter", "dragover"].forEach(function (type) {
    document.addEventListener(type, function (event) {
      var drop = event.target.closest && event.target.closest("[data-upload-drop]");
      if (!drop) return;
      event.preventDefault();
      drop.classList.add("is-over");
    });
  });
  ["dragleave", "drop"].forEach(function (type) {
    document.addEventListener(type, function (event) {
      var drop = event.target.closest && event.target.closest("[data-upload-drop]");
      if (!drop) return;
      event.preventDefault();
      drop.classList.remove("is-over");
      if (type === "drop" && event.dataTransfer && event.dataTransfer.files.length) {
        var box = drop.closest("[data-upload]");
        if (box.matches("[data-upload-many]")) {
          chooseFiles(box, event.dataTransfer.files, true);
        } else {
          drop.querySelector("[data-upload-input]").files = event.dataTransfer.files;
          showChosenFile(box);
        }
      }
    });
  });

  // A form sent back with what is wrong is a new form: the files chosen in the one sent, and the
  // files marked to be removed, are put back into it.
  var keptUploads = null;
  document.addEventListener("htmx:beforeSwap", function (event) {
    var form = event.detail.target;
    keptUploads = null;
    if (!form || !form.matches || !form.matches("#nv-dialog-form, #nv-page-form")) return;
    keptUploads = { id: form.id, files: {}, removed: [] };
    form.querySelectorAll("[data-upload-input]").forEach(function (input) {
      if (input.files && input.files.length) keptUploads.files[input.name] = input.files;
    });
    form.querySelectorAll("[data-upload-remove]:checked").forEach(function (box) {
      keptUploads.removed.push(box.value);
    });
  });
  document.addEventListener("htmx:afterSwap", function () {
    if (!keptUploads) return;
    var form = document.getElementById(keptUploads.id);
    var kept = keptUploads;
    keptUploads = null;
    if (!form) return;
    form.querySelectorAll("[data-upload-input]").forEach(function (input) {
      if (!kept.files[input.name]) return;
      input.files = kept.files[input.name];
      showChosenFile(input.closest("[data-upload]"));
    });
    form.querySelectorAll("[data-upload-remove]").forEach(function (box) {
      if (kept.removed.indexOf(box.value) === -1) return;
      box.checked = true;
      box.dispatchEvent(new Event("change", { bubbles: true }));
    });
  });
});

// Markdown fields: a part of the panel's script only pages with such a field load (see
// `loadParts` in resources/script/shared.js).
NavisParts.push(function markdown(nv) {
  "use strict";

  // Markdown fields: buttons and keys put marks around the selection or before its lines, Enter
  // goes on with a list, and the preview is drawn by the panel, cleaned, never in the page.
  function typeInto(area, text, selectFrom, selectTo) {
    area.focus();
    // Typed through the browser, so Ctrl+Z takes it back.
    if (!document.execCommand || !document.execCommand("insertText", false, text)) {
      area.setRangeText(text, area.selectionStart, area.selectionEnd, "end");
      area.dispatchEvent(new Event("input", { bubbles: true }));
    }
    if (selectFrom !== undefined) area.setSelectionRange(selectFrom, selectTo);
  }
  function wrapSelection(area, before, after) {
    var start = area.selectionStart;
    var end = area.selectionEnd;
    var value = area.value;
    var selected = value.slice(start, end);
    // Marks already around the selection come off.
    if (value.slice(start - before.length, start) === before && value.slice(end, end + after.length) === after) {
      area.setSelectionRange(start - before.length, end + after.length);
      typeInto(area, selected, start - before.length, start - before.length + selected.length);
      return;
    }
    typeInto(area, before + selected + after, start + before.length, start + before.length + selected.length);
  }
  var lineMarks = {
    "heading-2": { pattern: /^#{1,6} /, mark: function () { return "## "; } },
    "text-quote": { pattern: /^> ?/, mark: function () { return "> "; } },
    "list": { pattern: /^[-*] (?!\[[ xX]\] )/, mark: function () { return "- "; } },
    "list-ordered": { pattern: /^\d+\. /, mark: function (index) { return index + 1 + ". "; } },
    "list-todo": { pattern: /^[-*] \[[ xX]\] /, mark: function () { return "- [ ] "; } },
  };
  function markLines(area, kind) {
    var value = area.value;
    var from = value.lastIndexOf("\n", area.selectionStart - 1) + 1;
    var to = value.indexOf("\n", area.selectionEnd);
    if (to === -1) to = value.length;
    var lines = value.slice(from, to).split("\n");
    var marks = lineMarks[kind];
    var marked = lines.every(function (line) { return marks.pattern.test(line); });
    var text = lines.map(function (line, index) {
      return marked ? line.replace(marks.pattern, "") : marks.mark(index) + line;
    }).join("\n");
    area.setSelectionRange(from, to);
    // The caret goes after the block, ready for the words that follow the mark.
    typeInto(area, text, from + text.length, from + text.length);
  }
  function markdownTool(area, tool) {
    if (tool === "bold") return wrapSelection(area, "**", "**");
    if (tool === "italic") return wrapSelection(area, "_", "_");
    if (tool === "strikethrough") return wrapSelection(area, "~~", "~~");
    if (tool === "code") {
      var selected = area.value.slice(area.selectionStart, area.selectionEnd);
      return selected.indexOf("\n") === -1 ? wrapSelection(area, "`", "`") : wrapSelection(area, "```\n", "\n```");
    }
    if (tool === "link") {
      var start = area.selectionStart;
      var text = area.value.slice(start, area.selectionEnd);
      if (/^https?:\/\/\S+$/.test(text) || !text) {
        // An address chosen, or nothing: the words go in the brackets first.
        typeInto(area, "[](" + (text || "https://") + ")", start + 1, start + 1);
      } else {
        // Words chosen: the address is chosen next, ready to be typed over.
        typeInto(area, "[" + text + "](https://)", start + text.length + 3, start + text.length + 11);
      }
      return;
    }
    if (lineMarks[tool]) markLines(area, tool);
  }
  document.addEventListener("click", function (event) {
    var button = event.target.closest && event.target.closest("[data-markdown-tool]");
    if (!button) return;
    markdownTool(button.closest("[data-markdown]").querySelector("[data-markdown-input]"), button.dataset.markdownTool);
  });
  document.addEventListener("keydown", function (event) {
    var area = event.target;
    if (!area.matches || !area.matches("[data-markdown-input]") || event.isComposing) return;
    var key = event.key.toLowerCase();
    if ((event.ctrlKey || event.metaKey) && !event.altKey && !event.shiftKey) {
      var tool = { b: "bold", i: "italic", k: "link", e: "code" }[key];
      if (tool) {
        event.preventDefault();
        markdownTool(area, tool);
      }
      return;
    }
    if (key !== "enter" || event.shiftKey || event.ctrlKey || event.metaKey || area.selectionStart !== area.selectionEnd) return;
    // Enter in a list item starts the next one; in an empty one, ends the list with a blank
    // line, so what follows isn't read as part of the last item.
    var value = area.value;
    var caret = area.selectionStart;
    var lineStart = value.lastIndexOf("\n", caret - 1) + 1;
    var line = value.slice(lineStart, caret);
    var found = /^(\s*)([-*] \[[ xX]\] |[-*] |(\d+)\. |> )/.exec(line);
    if (!found) return;
    event.preventDefault();
    if (line === found[0]) {
      area.setSelectionRange(lineStart, caret);
      typeInto(area, "\n", lineStart + 1, lineStart + 1);
      return;
    }
    var mark = found[3] ? Number(found[3]) + 1 + ". " : found[2].replace(/\[[xX]\]/, "[ ]");
    typeInto(area, "\n" + found[1] + mark);
  });
  // Three modes: the text, its preview, or both side by side, which the preview follows as
  // the text changes. The reader's last choice of the text or both is kept for the next field.
  var markdownWide = matchMedia("(min-width: 64rem)");
  var markdownLiveLimit = 50000;
  function markdownBeside(box) {
    return markdownWide.matches && !box.closest("dialog");
  }
  function drawMarkdown(box) {
    var output = box.querySelector("[data-markdown-output]");
    var text = box.querySelector("[data-markdown-input]").value;
    if (box.markdownRequest) box.markdownRequest.abort();
    box.markdownRequest = null;
    if (!text.trim()) {
      output.innerHTML = "";
      output.textContent = output.dataset.empty;
      output.classList.add("is-empty");
      output.removeAttribute("aria-busy");
      return;
    }
    // One request at a time: a newer text drops the answer for an older one.
    var request = new AbortController();
    box.markdownRequest = request;
    output.setAttribute("aria-busy", "true");
    nv.panelFetch(box, document.body.dataset.panel + "/markdown", {
      method: "POST",
      headers: {
        "Content-Type": "application/x-www-form-urlencoded",
        "Accept": "text/html",
        "X-CSRF-Token": document.body.dataset.csrf || "",
      },
      body: new URLSearchParams({ text: text }),
      signal: request.signal,
    }).then(function (response) {
      if (!response.ok) throw new Error(String(response.status));
      return response.text();
    }).then(function (html) {
      // The panel cleaned it: no scripts, no handlers, links that open safely.
      output.classList.remove("is-empty");
      output.innerHTML = html;
    }).catch(function (error) {
      if (error.name === "AbortError") return;
      output.textContent = output.dataset.failed;
      output.classList.add("is-empty");
    }).finally(function () {
      if (box.markdownRequest !== request) return;
      box.markdownRequest = null;
      output.removeAttribute("aria-busy");
    });
  }
  function showMarkdownMode(box, mode) {
    if (mode === "side" && !markdownBeside(box)) mode = "write";
    box.dataset.markdownShown = mode;
    box.querySelectorAll("[data-markdown-mode]").forEach(function (button) {
      button.setAttribute("aria-selected", String(button.dataset.markdownMode === mode));
    });
    box.classList.toggle("is-beside", mode === "side");
    box.querySelector("[data-markdown-editor]").hidden = mode === "preview";
    box.querySelector(".nv-markdown-tools").hidden = mode === "preview";
    box.querySelector("[data-markdown-output]").hidden = mode === "write";
    box.querySelector("[data-markdown-note]").hidden = true;
    clearTimeout(box.markdownTimer);
    if (mode === "write") {
      if (box.markdownRequest) box.markdownRequest.abort();
      return;
    }
    var area = box.querySelector("[data-markdown-input]");
    // Shown again beside the preview, the text box measures its height anew.
    if (mode === "side") nv.autosize(area);
    drawMarkdown(box);
  }
  document.addEventListener("click", function (event) {
    var button = event.target.closest && event.target.closest("[data-markdown-mode]");
    if (!button) return;
    var box = button.closest("[data-markdown]");
    var mode = button.dataset.markdownMode;
    if (mode !== "preview") {
      try { localStorage.setItem("nv-markdown-mode", mode); } catch (error) {}
    }
    showMarkdownMode(box, mode);
    if (mode !== "preview") box.querySelector("[data-markdown-input]").focus();
  });
  // Side by side, the preview is drawn again once typing pauses; a very long text waits longer.
  document.addEventListener("input", function (event) {
    var area = event.target;
    if (!area.matches || !area.matches("[data-markdown-input]")) return;
    var box = area.closest("[data-markdown]");
    if (!box || box.dataset.markdownShown !== "side") return;
    var long = area.value.length > markdownLiveLimit;
    box.querySelector("[data-markdown-note]").hidden = !long;
    clearTimeout(box.markdownTimer);
    box.markdownTimer = setTimeout(function () { drawMarkdown(box); }, long ? 2000 : 400);
  });
  function rememberedMarkdownMode() {
    try { return localStorage.getItem("nv-markdown-mode") === "side" ? "side" : "write"; } catch (error) { return "write"; }
  }
  // Narrower than two columns fit, side by side falls back to the text; wide again, it returns.
  markdownWide.addEventListener("change", function () {
    var mode = rememberedMarkdownMode();
    document.querySelectorAll("[data-markdown][data-markdown-shown]").forEach(function (box) {
      var shown = box.dataset.markdownShown;
      if (shown === "side" || (shown === "write" && mode === "side")) showMarkdownMode(box, mode);
    });
  });
  function showMarkdownBars() {
    document.querySelectorAll("[data-markdown-bar][hidden]").forEach(function (bar) {
      var box = bar.closest("[data-markdown]");
      bar.hidden = false;
      // The script draws the preview in the field, so the page of its own isn't needed.
      var page = box.querySelector("[data-markdown-page]");
      if (page) page.hidden = true;
      if (rememberedMarkdownMode() === "side") showMarkdownMode(box, "side");
      else box.dataset.markdownShown = "write";
    });
  }
  document.addEventListener("htmx:afterSettle", showMarkdownBars);
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", showMarkdownBars);
  else showMarkdownBars();
});

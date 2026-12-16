// Shared: what several of the files use.
NavisParts.push(function shared(nv) {
  "use strict";

  // For the other files.
  nv.panelFetch = panelFetch;
  nv.readJson = readJson;
  nv.countForm = countForm;
  nv.within = within;
  nv.isPageSwap = isPageSwap;
  nv.loadLibrary = loadLibrary;
  nv.loadParts = loadParts;

  // A request of the script's own that needs the user signed in. It says what HTMX says of its
  // requests: that it comes from a script, the page it was sent from, and, inside a dialog or a
  // drawer, the page of its own that what the dialog shows has. After the session ended the
  // panel answers it as it answers HTMX, with `HX-Redirect` to the sign-in page, and the whole
  // page goes there; the promise then never settles, so the caller shows no failure meanwhile.
  function panelFetch(from, url, options) {
    var headers = { "HX-Request": "true", "HX-Current-URL": location.href };
    var dialog = from && from.closest("dialog[hx-headers]");
    if (dialog) {
      try {
        var page = JSON.parse(dialog.getAttribute("hx-headers"))["Navis-Page"];
        if (page) headers["Navis-Page"] = page;
      } catch (error) {}
    }
    options.credentials = "same-origin";
    options.headers = Object.assign(headers, options.headers);
    return fetch(url, options).then(function (response) {
      var signIn = response.headers.get("HX-Redirect");
      if (!signIn) return response;
      location.href = signIn;
      return new Promise(function () {});
    });
  }

  function readJson(id) {
    var element = document.getElementById(id);
    if (!element) return null;
    try {
      return JSON.parse(element.textContent);
    } catch (error) {
      return null;
    }
  }

  // A text with a form per count, separated by bars as the panel's translations write them
  // ("1 record selected|:count records selected"), in the form the page's language takes.
  function countForm(forms, count) {
    var list = (forms || "").split("|");
    var kind = new Intl.PluralRules(document.documentElement.lang || "en").select(count);
    var index = list.length < 3 ? (kind === "one" ? 0 : 1) : kind === "one" ? 0 : kind === "few" ? 1 : 2;
    return list[Math.min(index, list.length - 1)].replace(/:count/g, String(count));
  }

  // The elements matching `selector` in `root`, `root` itself included.
  function within(root, selector) {
    var found = Array.prototype.slice.call(root.querySelectorAll(selector));
    if (root.matches && root.matches(selector)) found.unshift(root);
    return found;
  }

  // A swap of the whole page, which `pageReady` sets up; the other settling work leaves it to it,
  // so each part of a new page is set up once.
  function isPageSwap(event) {
    return event.detail.target === document.body;
  }

  // A vendor library, loaded once from the panel's own origin the first time a page needs it;
  // `name` is the global it defines.
  var libraries = {};
  function loadLibrary(src, name) {
    if (window[name]) return Promise.resolve();
    if (!libraries[name]) {
      libraries[name] = new Promise(function (resolve, reject) {
        var script = document.createElement("script");
        script.src = src;
        script.addEventListener("load", resolve);
        script.addEventListener("error", function () { delete libraries[name]; reject(); });
        document.head.appendChild(script);
      });
    }
    return libraries[name];
  }

  // A file of this script that only some pages need, such as the one for Markdown fields, isn't
  // joined with the others. What needs one names it and says where it is, as
  // `data-part="markdown" data-script="…"`; it is loaded the first time such an element shows,
  // on the page or in what HTMX swapped in. The file's function has the part's name.
  function loadParts(root) {
    within(root || document, "[data-part]").forEach(function (element) {
      var part = element.dataset.part;
      if (!nv.parts[part]) loadLibrary(element.dataset.script, "navis:" + part).catch(function () {});
    });
  }

  // What this browser (`localStorage`) or this tab (`sessionStorage`) keeps for the panel. One
  // that forbids storage throws at the very mention: the panel works on and remembers nothing.
  nv.recall = function (storage, key) {
    try { return window[storage].getItem(key); } catch (error) { return null; }
  };
  nv.remember = function (storage, key, value) {
    try { window[storage].setItem(key, value); } catch (error) {}
  };

  // The scripts a plugin's blocks need, `data-scripts` with their addresses: each is loaded
  // once, after the one named before it. One that doesn't come is said in the console, and the
  // rest still load.
  function loadScripts(root) {
    within(root || document, "[data-scripts]").forEach(function (element) {
      JSON.parse(element.dataset.scripts).reduce(function (before, src) {
        return before.then(function () { return loadLibrary(src, src); }).catch(function () {
          console.error("Navis: the script " + src + " didn't load.");
        });
      }, Promise.resolve());
    });
  }

  // Tells the scripts of plugins that `root` came to the page: the document, or a piece of it.
  nv.ready = function (root) {
    loadScripts(root);
    document.dispatchEvent(new CustomEvent("navis:ready", { detail: { root: root } }));
  };
});

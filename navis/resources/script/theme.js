// The theme, the density and the sidebar.
NavisParts.push(function theme(nv) {
  "use strict";

  // For the other files.
  nv.applyTheme = applyTheme;
  nv.showDensity = showDensity;
  nv.syncSidebar = syncSidebar;
  nv.openDrawer = openDrawer;
  nv.restoreSidebarScroll = restoreSidebarScroll;

  var root = document.documentElement;

  // Theme: light, dark or following the system; density: compact, comfortable or spacious.
  // Each is a form of the user menu the server answers with a cookie; here a pick shows at
  // once and the form is sent in the background.
  var prefersDark = matchMedia("(prefers-color-scheme: dark)");

  function applyTheme() {
    var theme = root.dataset.userTheme || "system";
    var dark = theme === "dark" || (theme === "system" && prefersDark.matches);
    root.dataset.theme = dark ? "dark" : "light";
    document.querySelectorAll("[data-theme-choice]").forEach(function (button) {
      button.setAttribute("aria-checked", String(button.dataset.themeChoice === theme));
    });
  }

  prefersDark.addEventListener("change", applyTheme);

  function showDensity() {
    document.querySelectorAll("[data-density-choice]").forEach(function (button) {
      button.setAttribute("aria-checked", String(button.dataset.densityChoice === root.dataset.density));
    });
  }

  function pickLook(button) {
    if (button.hasAttribute("data-theme-choice")) {
      root.dataset.userTheme = button.dataset.themeChoice;
      applyTheme();
    } else {
      root.dataset.density = button.dataset.densityChoice;
      showDensity();
    }
    var body = new URLSearchParams(new FormData(button.form));
    body.set(button.name, button.value);
    fetch(button.form.action, {
      method: "POST",
      body: body,
      credentials: "same-origin",
      headers: { "X-Requested-With": "XMLHttpRequest" },
    }).catch(function () {});
  }

  // Sidebar: on wide screens its button folds it to a rail of icons or hides it, as
  // the panel says (remembered); on narrow screens it slides in over the page.
  var narrow = matchMedia("(max-width: 52rem)");
  nv.narrow = narrow;

  // The button that opened the drawer, to give the focus back to.
  var drawerOpener = null;

  // What the sidebar's buttons and screen readers see: whether it is open, and, on
  // narrow screens, a closed drawer out of reach of the keyboard as well as the eye.
  function syncSidebar() {
    var sidebar = document.getElementById("nv-sidebar");
    var open = narrow.matches
      ? root.hasAttribute("data-sidebar-open")
      : root.dataset.sidebar !== "collapsed" && root.dataset.sidebar !== "hidden";
    if (sidebar) sidebar.inert = narrow.matches && !open;
    document.querySelectorAll("[data-sidebar-toggle]").forEach(function (toggle) {
      toggle.setAttribute("aria-expanded", String(open));
    });
  }

  function visible(element) {
    return element && element.getClientRects().length > 0 && !element.closest("[inert]");
  }

  function openDrawer(open, opener) {
    var scrim = document.querySelector(".nv-scrim");
    var main = document.querySelector(".nv-main");
    var wasOpen = root.hasAttribute("data-sidebar-open");
    if (open) root.setAttribute("data-sidebar-open", "");
    else root.removeAttribute("data-sidebar-open");
    if (scrim) scrim.hidden = !open;
    // While the drawer is open the page behind it cannot be reached.
    if (main) main.inert = open;
    syncSidebar();
    if (open) {
      drawerOpener = opener || document.activeElement;
      var first = document.querySelector("#nv-sidebar a, #nv-sidebar button");
      if (first) first.focus();
    } else if (wasOpen) {
      // Back to the button that opened it, or else the first toggle that can be seen.
      var back = visible(drawerOpener)
        ? drawerOpener
        : Array.prototype.find.call(document.querySelectorAll("[data-sidebar-toggle]"), visible);
      if (back) back.focus();
      drawerOpener = null;
    }
  }

  function toggleSidebar(opener) {
    if (narrow.matches) {
      openDrawer(!root.hasAttribute("data-sidebar-open"), opener);
      return;
    }
    var mode = root.dataset.sidebarMode;
    if (mode === "fixed") return;
    var folded = mode === "hidden" ? "hidden" : "collapsed";
    var isFolded = root.dataset.sidebar === folded;
    if (isFolded) delete root.dataset.sidebar;
    else root.dataset.sidebar = folded;
    localStorage.setItem("nv-sidebar", isFolded ? "expanded" : "collapsed");
    nv.hideTooltip();
    syncSidebar();
  }

  document.addEventListener("keydown", function (event) {
    if (event.key === "Escape" && root.hasAttribute("data-sidebar-open")) openDrawer(false);
  });
  // A drawer opened on a narrow window closes once the window is wide: the sidebar is
  // back in the page then. The resize check covers browsers that skip the change
  // event when the window goes wide and narrow again quickly.
  narrow.addEventListener("change", function () {
    openDrawer(false);
    syncSidebar();
  });
  window.addEventListener("resize", function () {
    if (!narrow.matches && root.hasAttribute("data-sidebar-open")) openDrawer(false);
  });

  // The sidebar keeps its scroll position from page to page; on the first visit it
  // scrolls the active item into view.
  function restoreSidebarScroll() {
    var sidebar = document.getElementById("nv-sidebar");
    if (!sidebar) return;
    sidebar.addEventListener("scroll", nv.hideTooltip, { passive: true });
    var saved = sessionStorage.getItem("nv-sidebar-scroll");
    if (saved !== null) {
      sidebar.scrollTop = Number(saved);
      return;
    }
    var active = sidebar.querySelector('[aria-current="page"]');
    if (active) active.scrollIntoView({ block: "nearest" });
  }

  window.addEventListener("pagehide", function () {
    var sidebar = document.getElementById("nv-sidebar");
    if (sidebar) sessionStorage.setItem("nv-sidebar-scroll", String(sidebar.scrollTop));
  });

  document.addEventListener("click", function (event) {
    var target = event.target.closest(
      "[data-theme-choice], [data-density-choice], [data-sidebar-toggle], [data-sidebar-close]"
    );
    if (!target) return;
    // The menu's toggle and the scrim are links for when there is no script; here they
    // open and close the drawer in place instead.
    event.preventDefault();
    if (target.hasAttribute("data-sidebar-toggle")) toggleSidebar(target);
    else if (target.hasAttribute("data-sidebar-close")) openDrawer(false);
    else pickLook(target);
  });
});

// Charts: a part of the panel's script only pages with a chart load (see `loadParts` in
// resources/script/shared.js), with Chart.js, which draws them.
NavisParts.push(function charts(nv) {
  "use strict";

  // The server writes a chart's numbers into `data-chart` of an empty element, and Chart.js
  // draws them on a canvas this file puts there. The server never sends a canvas, so when the
  // same chart comes again in a refreshed block, with the same id, the canvas moves into the
  // new element and goes on from the numbers it shows; one whose element is gone is destroyed.
  var root = document.documentElement;
  var drawn = [];
  var loading = false;
  var failed = false;
  var still = matchMedia("(prefers-reduced-motion: reduce)");

  function sync() {
    var areas = Array.prototype.slice.call(document.querySelectorAll("[data-chart]"));
    var left = drawn.filter(function (one) { return !one.area.isConnected; });
    drawn = drawn.filter(function (one) { return one.area.isConnected; });
    areas.forEach(function (area) {
      var one = drawn.find(function (other) { return other.area === area; });
      if (!one) {
        one = left.find(function (other) { return other.area.id === area.id; });
        if (one) {
          left.splice(left.indexOf(one), 1);
          drawn.push(one);
          // The table stays as the user left it.
          if (tableOf(one.area) && tableOf(area)) tableOf(area).open = tableOf(one.area).open;
          one.area = area;
        }
      }
      if (one) refresh(one);
      else if (window.Chart) create(area);
      else load(area);
    });
    left.forEach(function (one) { one.chart.destroy(); });
  }

  function tableOf(area) {
    return area.parentElement && area.parentElement.querySelector(".nv-chart-table");
  }

  // Without Chart.js the numbers show as the table.
  function load(area) {
    if (failed) return showTable(area);
    if (loading) return;
    loading = true;
    nv.loadLibrary(area.dataset.library, "Chart").catch(function () { failed = true; }).then(function () {
      loading = false;
      sync();
    });
  }
  function showTable(area) {
    if (area.hidden) return;
    area.hidden = true;
    if (tableOf(area)) tableOf(area).open = true;
  }

  function create(area) {
    var box = document.createElement("div");
    box.className = "nv-chart-box";
    var canvas = document.createElement("canvas");
    box.appendChild(canvas);
    area.appendChild(box);
    var config = JSON.parse(area.dataset.chart);
    var chart = new window.Chart(canvas, {
      type: config.kind === "donut" ? "doughnut" : config.kind,
      data: { labels: config.labels, datasets: datasetsOf(config, area) },
      options: optionsOf(config, area),
    });
    drawn.push({ area: area, box: box, chart: chart, data: area.dataset.chart });
  }

  function refresh(one) {
    if (one.box.parentNode !== one.area) one.area.appendChild(one.box);
    if (one.data === one.area.dataset.chart) return;
    one.data = one.area.dataset.chart;
    paint(one);
    one.chart.update();
  }

  // Puts what the element says now into the chart. A set of numbers stays the object it was, so
  // the bars go from their old height to the new one, and one hidden in the legend stays hidden.
  function paint(one) {
    var config = JSON.parse(one.data);
    var sets = one.chart.data.datasets;
    one.chart.data.labels = config.labels;
    one.chart.data.datasets = datasetsOf(config, one.area).map(function (set, at) {
      return sets[at] ? Object.assign(sets[at], set) : set;
    });
    one.chart.options = optionsOf(config, one.area);
  }

  // At once: with animations off, as `update("none")` leaves the bars in the old colours.
  function repaint() {
    drawn.forEach(function (one) {
      paint(one);
      one.chart.options.animation = false;
      one.chart.update();
    });
  }

  // ---- Colours ----
  // A colour of the stylesheet as `rgba()`, the form Chart.js can read: drawn on one pixel and
  // read back, as the theme may write it in any way the browser knows, `color-mix()` among them.
  var pixel = null;
  function colorOf(area, variable, alpha) {
    var probe = document.createElement("span");
    probe.style.color = "var(" + variable + ")";
    area.appendChild(probe);
    var css = getComputedStyle(probe).color;
    probe.remove();
    if (!pixel) {
      var canvas = document.createElement("canvas");
      canvas.width = canvas.height = 1;
      pixel = canvas.getContext("2d", { willReadFrequently: true });
    }
    pixel.clearRect(0, 0, 1, 1);
    pixel.fillStyle = css;
    pixel.fillRect(0, 0, 1, 1);
    var rgba = pixel.getImageData(0, 0, 1, 1).data;
    return "rgba(" + rgba[0] + "," + rgba[1] + "," + rgba[2] + "," + (alpha || rgba[3] / 255) + ")";
  }
  // The palette has eight colours; a ninth begins it again, paler.
  function seriesColor(area, at, name, alpha) {
    return colorOf(area, "--nv-chart-" + (name || (at % 8) + 1), alpha || (at >= 8 && !name ? 0.5 : 0));
  }

  // ---- What Chart.js draws ----
  var pointStyles = ["circle", "rect", "triangle", "rectRot"];

  function datasetsOf(config, area) {
    var surface = colorOf(area, "--nv-surface");
    return config.series.map(function (series, at) {
      var set = { label: series.label, data: series.values, shown: series.shown };
      if (config.kind === "donut") {
        set.data = series.values.map(function (value) { return Math.max(value, 0); });
        set.backgroundColor = config.labels.map(function (_, slice) { return seriesColor(area, slice); });
        set.borderColor = surface;
        set.borderWidth = 2;
        set.hoverOffset = 4;
        return set;
      }
      var color = seriesColor(area, at, series.color);
      set.markColor = color;
      if (config.kind === "bar") {
        set.backgroundColor = color;
        set.borderColor = surface;
        // Bars on each other are kept apart by a line of the card's colour.
        set.borderWidth = config.stacked ? 1 : 0;
        set.borderSkipped = config.stacked ? false : "start";
        set.borderRadius = config.stacked ? 2 : 4;
        set.maxBarThickness = 40;
        set.pointStyle = "rectRounded";
        return set;
      }
      var few = config.labels.length <= 31;
      set.borderColor = color;
      set.borderWidth = 2;
      set.fill = config.series.length === 1 ? "origin" : false;
      set.backgroundColor = seriesColor(area, at, series.color, 0.1);
      set.pointStyle = pointStyles[at % pointStyles.length];
      set.pointBackgroundColor = color;
      set.pointBorderColor = surface;
      set.pointBorderWidth = few ? 1.5 : 0;
      set.pointRadius = few ? 4.5 : 0;
      set.pointHoverRadius = 6;
      return set;
    });
  }

  function optionsOf(config, area) {
    var style = getComputedStyle(area);
    var rtl = style.direction === "rtl";
    var donut = config.kind === "donut";
    var muted = colorOf(area, "--nv-muted");
    var tip = colorOf(area, "--nv-canvas");
    var font = { family: style.fontFamily, size: parseFloat(style.fontSize) };
    var options = {
      responsive: true,
      maintainAspectRatio: false,
      locale: root.lang || "en",
      animation: still.matches ? false : { duration: 400 },
      color: muted,
      font: font,
      interaction: donut ? { mode: "nearest", intersect: true } : { mode: "index", intersect: false },
      plugins: {
        legend: {
          display: donut || config.series.length > 1,
          position: "bottom",
          rtl: rtl,
          textDirection: rtl ? "rtl" : "ltr",
          labels: {
            color: muted,
            font: font,
            usePointStyle: true,
            boxWidth: 8,
            boxHeight: 8,
            padding: 12,
            generateLabels: legendOf,
          },
        },
        tooltip: {
          rtl: rtl,
          textDirection: rtl ? "rtl" : "ltr",
          backgroundColor: colorOf(area, "--nv-ink"),
          titleColor: tip,
          bodyColor: tip,
          titleFont: Object.assign({ weight: 600 }, font),
          bodyFont: font,
          padding: 10,
          cornerRadius: 6,
          boxWidth: 8,
          boxHeight: 8,
          boxPadding: 4,
          usePointStyle: true,
          callbacks: { title: titleOf, label: valueOf, labelColor: markOf },
        },
      },
    };
    // Chart.js keeps no room for the last name of a line that runs from right to left.
    if (rtl && config.kind === "line") options.layout = { padding: { left: 12 } };
    if (donut) options.cutout = "62%";
    else options.scales = scalesOf(config, area, { rtl: rtl, muted: muted, font: font });
    return options;
  }

  function scalesOf(config, area, look) {
    var line = colorOf(area, "--nv-line");
    var zero = colorOf(area, "--nv-line-strong");
    var values = [].concat.apply([], config.series.map(function (series) { return series.values; }))
      .filter(function (value) { return value !== null; });
    var least = Math.min.apply(null, values);
    var most = Math.max.apply(null, values);
    var whole = values.every(function (value) { return Number.isInteger(value); });
    return {
      x: {
        stacked: config.stacked,
        reverse: look.rtl,
        // A line's only point stands in the middle, not on the edge.
        offset: config.kind === "bar" || config.labels.length === 1,
        grid: { display: false },
        border: { color: line },
        ticks: {
          color: look.muted,
          font: look.font,
          callback: function (value) { return apart(cut(this.getLabelForValue(value), 16)); },
        },
      },
      y: {
        stacked: config.stacked,
        position: look.rtl ? "right" : "left",
        // Bars stand on zero, or their lengths would lie; a line far above it is drawn closer.
        beginAtZero: config.kind === "bar" || least === most || least <= most / 2,
        grid: { drawTicks: false, color: function (context) { return context.tick && context.tick.value === 0 ? zero : line; } },
        border: { display: false },
        ticks: {
          color: look.muted,
          font: look.font,
          maxTicksLimit: 6,
          precision: whole ? 0 : undefined,
          padding: 8,
          callback: axisText(config),
        },
      },
    };
  }

  // Text of one direction on a page of the other, "-$20" among Hebrew, keeps its own order.
  function apart(text) {
    return "\u2068" + text + "\u2069";
  }

  // A long text ends in an ellipsis beside the chart; the tip has all of it.
  function cut(text, most) {
    var letters = Array.from(text);
    return letters.length > most ? letters.slice(0, most - 1).join("").trimEnd() + "…" : text;
  }

  // The numbers along the side, the only ones the server can't write ahead: in the page's
  // language, the currency where the server puts it, and shortened from a million on, "$2.5M".
  function axisText(config) {
    var money = config.money;
    var decimals = config.decimals === null ? (money ? money.decimals : 0) : config.decimals;
    return function (value, index, ticks) {
      return apart(written(value, ticks));
    };
    function written(value, ticks) {
      var step = ticks.length > 1 ? Math.abs(ticks[1].value - ticks[0].value) : 1;
      var big = ticks.some(function (tick) { return Math.abs(tick.value) >= 1e6; });
      var whole = ticks.every(function (tick) { return Number.isInteger(tick.value); });
      var most = whole ? 0 : Math.min(10, Math.max(decimals, Math.ceil(-Math.log10(step) - 1e-9)));
      var options = big
        ? { notation: "compact", maximumFractionDigits: 2 }
        : { minimumFractionDigits: whole ? 0 : Math.min(decimals, most), maximumFractionDigits: most };
      if (!money) return new Intl.NumberFormat(root.lang || "en", options).format(value);
      var pattern = value < 0 ? money.below : money.above;
      if (pattern.split("1").length !== 2) {
        options.style = "currency";
        options.currency = money.currency;
        return new Intl.NumberFormat(root.lang || "en", options).format(value);
      }
      var number = new Intl.NumberFormat(root.lang || "en", options).format(Math.abs(value));
      return pattern.replace("1", function () { return number; });
    }
  }

  function titleOf(items) {
    return items.length ? apart(items[0].label) : "";
  }
  function valueOf(item) {
    return " " + apart(item.dataset.label) + ": " + apart(item.dataset.shown[item.dataIndex]);
  }
  function markOf(item) {
    var color = item.dataset.markColor || item.dataset.backgroundColor[item.dataIndex];
    return { borderColor: color, backgroundColor: color, borderWidth: 0 };
  }

  // The legend in the colours of the marks, not of the wash under a line.
  function legendOf(chart) {
    var own = chart.config.type === "doughnut" ? window.Chart.overrides.doughnut : window.Chart.defaults;
    return own.plugins.legend.labels.generateLabels(chart).map(function (item) {
      var set = chart.data.datasets[item.datasetIndex || 0];
      item.text = apart(cut(item.text, 28));
      item.lineWidth = 0;
      if (set.markColor) item.fillStyle = set.markColor;
      return item;
    });
  }

  // Whatever changes the page, a swap, a dialog that closes or the panel's own script, changes
  // its elements: the charts follow before the next paint.
  new MutationObserver(function (changes) {
    var look = changes.some(function (change) {
      return change.target === root && change.type === "attributes";
    });
    sync();
    if (look) repaint();
  }).observe(root, {
    childList: true,
    subtree: true,
    attributes: true,
    attributeFilter: ["data-chart", "data-theme", "data-density"],
  });
  sync();
});

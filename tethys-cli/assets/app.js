// Tethys viewer: one stage layer as a full-domain image in a Leaflet CRS.Simple map
// (D-14), with controls to step through every stage and layer, set the heat map
// (colour map, range, log, hillshade) with a legend, edit parameter overrides, and
// click a cell to inspect it at every stage. The page state is the JSON twin,
// embedded in #state by the server. Text is only ever set via textContent.
(function () {
  'use strict';

  var state = JSON.parse(document.getElementById('state').textContent);
  var stages = state.catalogue.stages;
  var W = state.width;
  var H = state.height;
  // The canonical page URL carries exactly the requested render options.
  var requested = new URLSearchParams(state.page_url.replace(/^\/\?/, ''));
  var view = {
    seed: state.seed,
    k: state.k[0] + ',' + state.k[1],
    stage: state.stage,
    layer: state.layer,
    cmap: requested.get('cmap') || '',
    min: requested.get('min') || '',
    max: requested.get('max') || '',
    log: requested.get('log') === '1',
    hs: requested.get('hs') !== '0'
  };

  // note: mirrors serve.rs canonical_query and pct (seed, k, stage, layer, cmap, min,
  // max, log, hs, then the p.* pairs sorted by key; encodeURIComponent with ','
  // kept literal; render keys only when not default). Deliberate two-place
  // duplication so the URL needs no round trip.
  function enc(v) {
    return encodeURIComponent(String(v)).replace(/%2C/g, ',');
  }
  function query(v, overrides) {
    var parts = [
      'seed=' + enc(v.seed),
      'k=' + enc(v.k),
      'stage=' + enc(v.stage),
      'layer=' + enc(v.layer)
    ];
    if (v.cmap) parts.push('cmap=' + enc(v.cmap));
    if (v.min !== '' && v.max !== '') {
      parts.push('min=' + enc(v.min));
      parts.push('max=' + enc(v.max));
    }
    if (v.log) parts.push('log=1');
    if (!v.hs) parts.push('hs=0');
    (overrides || state.overrides_flat).forEach(function (kv) {
      parts.push('p.' + enc(kv[0]) + '=' + enc(kv[1]));
    });
    return parts.join('&');
  }

  function stageIndex(name) {
    for (var i = 0; i < stages.length; i++) {
      if (stages[i].name === name) return i;
    }
    return -1;
  }
  function layerSpec() {
    var layers = stages[stageIndex(view.stage)].layers;
    for (var i = 0; i < layers.length; i++) {
      if (layers[i].name === view.layer) return layers[i];
    }
    return layers[0];
  }

  // CRS.Simple takes [y, x]; north is up, so row z maps to lat -z (Pitfall 10).
  var bounds = [[-H, 0], [0, W]];
  var pad = Math.max(W, H) / 2;
  var map = L.map('map', {
    crs: L.CRS.Simple,
    minZoom: -4,
    maxZoom: 4,
    zoomSnap: 0.25,
    maxBounds: [[-H - pad, -pad], [pad, W + pad]]
  });
  var overlay = L.imageOverlay(state.map_url, bounds, { className: 'pixelated' }).addTo(map);
  map.fitBounds(bounds);

  // ---- control panel (#controls; the server's #inspector sits below it) ----
  var panel = document.getElementById('controls');
  function el(tag, cls, text) {
    var node = document.createElement(tag);
    if (cls) node.className = cls;
    if (text !== undefined) node.textContent = text;
    return node;
  }
  function field(labelText, control, parent) {
    var label = el('label', 'field');
    label.appendChild(el('span', 'field-name', labelText));
    label.appendChild(control);
    (parent || panel).appendChild(label);
    return control;
  }
  function button(text, parent) {
    var b = parent.appendChild(el('button', null, text));
    b.type = 'button';
    return b;
  }
  function checkbox(labelText, parent) {
    var label = parent.appendChild(el('label', 'check'));
    var box = label.appendChild(el('input'));
    box.type = 'checkbox';
    label.appendChild(document.createTextNode(' ' + labelText));
    return box;
  }

  panel.appendChild(el('h1', null, 'Tethys'));

  var seedInput = field('Seed', el('input'));
  seedInput.value = view.seed;
  seedInput.spellcheck = false;
  var kInput = field('Continent k (X,Z)', el('input'));
  kInput.value = view.k;
  kInput.spellcheck = false;

  var stageSelect = field('Stage', el('select'));
  stages.forEach(function (s) {
    stageSelect.appendChild(el('option', null, s.name)).value = s.name;
  });
  var layerSelect = field('Layer', el('select'));

  var steps = panel.appendChild(el('div', 'steps'));
  var prevButton = button('Previous stage', steps);
  var nextButton = button('Next stage', steps);

  // ---- heat map (VWR-03) ----
  panel.appendChild(el('h2', null, 'Heat map'));
  var cmapSelect = field('Colour map', el('select'));
  [['', 'auto (layer default)'], ['viridis', 'viridis'], ['vik', 'vik'],
    ['categorical', 'categorical']].forEach(function (c) {
    cmapSelect.appendChild(el('option', null, c[1])).value = c[0];
  });
  var range = panel.appendChild(el('div', 'range'));
  var minInput = field('Min', el('input'), range);
  var maxInput = field('Max', el('input'), range);
  minInput.inputMode = 'decimal';
  maxInput.inputMode = 'decimal';
  var rangeButtons = panel.appendChild(el('div', 'steps'));
  var applyButton = button('Apply range', rangeButtons);
  var resetButton = button('Reset range', rangeButtons);
  var switches = panel.appendChild(el('div', 'switches'));
  var logBox = checkbox('Log scale', switches);
  var hsBox = checkbox('Hillshade', switches);
  // The legend is as tall as the map (one row per cell row), so it is shown at its
  // native size at the foot of the panel, below the inspector, where its labels stay
  // legible.
  var legendBox = document.getElementById('panel').appendChild(el('div', 'legend-box'));
  legendBox.appendChild(el('h2', null, 'Legend'));
  var legend = legendBox.appendChild(el('img', 'legend'));
  legend.alt = 'legend';
  legend.src = state.legend_url;

  var info = el('dl', 'info');
  panel.appendChild(info);
  var status = panel.appendChild(el('p', 'status'));

  // ---- parameter overrides (VWR-02, D-06) ----
  panel.appendChild(el('h2', null, 'Overrides'));
  var overrideList = panel.appendChild(el('ul', 'overrides'));
  var overrideInput = field('Add section.field=value', el('input'));
  overrideInput.spellcheck = false;
  overrideInput.placeholder = 'relief.noise_amplitude_m=0';
  var addButton = button('Add override', panel.appendChild(el('div', 'steps')));

  function fillLayers() {
    while (layerSelect.firstChild) layerSelect.removeChild(layerSelect.firstChild);
    stages[stageIndex(view.stage)].layers.forEach(function (l) {
      layerSelect.appendChild(el('option', null, l.name)).value = l.name;
    });
    layerSelect.value = view.layer;
  }

  function showControls() {
    cmapSelect.value = view.cmap;
    minInput.value = view.min;
    maxInput.value = view.max;
    logBox.checked = view.log;
    hsBox.checked = view.hs;
  }

  function showInfo() {
    var spec = layerSpec();
    var rows = [
      ['Stage', view.stage],
      ['Layer', view.layer],
      ['Units', spec.units],
      ['Meaning', spec.meaning],
      ['Seed / k', view.seed + ' / ' + view.k],
      ['Domain', W + ' x ' + H + ' cells, ' + state.metres_per_cell + ' m/cell']
    ];
    while (info.firstChild) info.removeChild(info.firstChild);
    rows.forEach(function (r) {
      info.appendChild(el('dt', null, r[0]));
      info.appendChild(el('dd', null, String(r[1])));
    });
    var i = stageIndex(view.stage);
    prevButton.disabled = i <= 0;
    nextButton.disabled = i >= stages.length - 1;
    document.title = 'Tethys ' + view.stage + '/' + view.layer + ' seed ' + view.seed + ' k ' + view.k;
  }

  // Stage, layer and render options share the domain size, so swapping the images
  // keeps pan and zoom.
  function showView() {
    var q = query(view);
    status.textContent = '';
    overlay.setUrl('/map.png?' + q);
    legend.src = '/legend.png?' + q;
    history.replaceState(null, '', '/?' + q);
    stageSelect.value = view.stage;
    fillLayers();
    showControls();
    showInfo();
  }

  // A new layer starts from its own defaults; hillshade stays as chosen.
  function resetRender() {
    view.cmap = '';
    view.min = '';
    view.max = '';
    view.log = false;
  }

  function setStage(name) {
    view.stage = name;
    view.layer = stages[stageIndex(name)].layers[0].name;
    resetRender();
    showView();
  }

  stageSelect.addEventListener('change', function () {
    setStage(stageSelect.value);
  });
  layerSelect.addEventListener('change', function () {
    view.layer = layerSelect.value;
    resetRender();
    showView();
  });
  prevButton.addEventListener('click', function () {
    var i = stageIndex(view.stage);
    if (i > 0) setStage(stages[i - 1].name);
  });
  nextButton.addEventListener('click', function () {
    var i = stageIndex(view.stage);
    if (i < stages.length - 1) setStage(stages[i + 1].name);
  });

  cmapSelect.addEventListener('change', function () {
    view.cmap = cmapSelect.value;
    showView();
  });
  // Numbers go into the URL in JavaScript's shortest form; the server accepts any
  // finite decimal and canonicalises it on the next full load.
  function number(text) {
    var t = text.trim();
    if (t === '') return null;
    var n = Number(t);
    return isFinite(n) ? String(n) : null;
  }
  applyButton.addEventListener('click', function () {
    var lo = number(minInput.value);
    var hi = number(maxInput.value);
    if (lo === null || hi === null) {
      status.textContent = 'Min and max must both be finite numbers.';
      return;
    }
    view.min = lo;
    view.max = hi;
    showView();
  });
  resetButton.addEventListener('click', function () {
    view.min = '';
    view.max = '';
    showView();
  });
  logBox.addEventListener('change', function () {
    view.log = logBox.checked;
    showView();
  });
  hsBox.addEventListener('change', function () {
    view.hs = hsBox.checked;
    showView();
  });

  // Seed, k or overrides can change the domain size, so load a fresh page.
  function reload(overrides) {
    var v = {};
    Object.keys(view).forEach(function (key) {
      v[key] = view[key];
    });
    v.seed = seedInput.value.trim();
    v.k = kInput.value.replace(/\s+/g, '');
    location.assign('/?' + query(v, overrides));
  }
  seedInput.addEventListener('change', function () {
    reload();
  });
  kInput.addEventListener('change', function () {
    reload();
  });

  function showOverrides() {
    while (overrideList.firstChild) overrideList.removeChild(overrideList.firstChild);
    if (state.overrides_flat.length === 0) {
      overrideList.appendChild(el('li', 'none', 'none (Rust defaults)'));
    }
    state.overrides_flat.forEach(function (kv) {
      var item = overrideList.appendChild(el('li'));
      item.appendChild(el('code', null, kv[0] + '=' + kv[1]));
      var remove = button('Remove', item);
      remove.addEventListener('click', function () {
        reload(state.overrides_flat.filter(function (other) {
          return other[0] !== kv[0];
        }));
      });
    });
  }
  addButton.addEventListener('click', function () {
    var text = overrideInput.value.trim();
    var eq = text.indexOf('=');
    var key = eq > 0 ? text.slice(0, eq).trim().replace(/^p\./, '') : '';
    var value = eq > 0 ? text.slice(eq + 1).trim() : '';
    if (!/^[a-z0-9_]+\.[a-z0-9_]+$/.test(key) || value === '') {
      status.textContent = 'Overrides look like section.field=value, for example relief.noise_amplitude_m=0.';
      return;
    }
    var next = state.overrides_flat.filter(function (kv) {
      return kv[0] !== key;
    });
    next.push([key, value]);
    next.sort(function (a, b) {
      return a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0;
    });
    reload(next);
  });

  // A refused render (for example log scale on a signed layer) is a 400; ask for the
  // same URL as JSON to show the server's reason. Plain-text errors (404, 421, 403)
  // show their HTTP status; a failed fetch shows its error.
  overlay.on('error', function () {
    var url = '/map.png?' + query(view);
    status.textContent = 'Map image failed to load.';
    fetch(url, { headers: { Accept: 'application/json' } })
      .then(function (resp) {
        return resp.json().catch(function () {
          return { error: 'HTTP ' + resp.status };
        });
      })
      .then(function (body) {
        if (body && body.error && url === '/map.png?' + query(view)) {
          status.textContent = (body.field ? body.field + ': ' : '') + body.error;
        }
      })
      .catch(function (err) {
        if (url === '/map.png?' + query(view)) {
          status.textContent = 'Map image failed to load: ' + err;
        }
      });
  });

  // VWR-04: a click on cell (x, z) asks the server for that cell at every stage and
  // swaps the returned table into #inspector. Row z is lat -z (Pitfall 10).
  map.on('click', function (e) {
    var x = Math.floor(e.latlng.lng);
    var z = Math.floor(-e.latlng.lat);
    if (x < 0 || x >= W || z < 0 || z >= H) return;
    htmx.ajax('GET', '/cell?' + query(view) + '&x=' + x + '&z=' + z, {
      target: '#inspector',
      swap: 'innerHTML'
    });
  });

  stageSelect.value = view.stage;
  fillLayers();
  showControls();
  showInfo();
  showOverrides();
  // Keep the address bar on the canonical URL for the current view.
  history.replaceState(null, '', state.page_url);
})();

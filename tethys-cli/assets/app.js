// Tethys viewer: one stage layer as a full-domain image in a Leaflet CRS.Simple map
// (D-14), with controls to step through every stage and layer. The page state is the
// JSON twin, embedded in #state by the server. Text is only ever set via textContent.
(function () {
  'use strict';

  var state = JSON.parse(document.getElementById('state').textContent);
  var stages = state.catalogue.stages;
  var W = state.width;
  var H = state.height;
  var view = {
    seed: state.seed,
    k: state.k[0] + ',' + state.k[1],
    stage: state.stage,
    layer: state.layer
  };

  // note: mirrors serve.rs canonical_query and pct (seed, k, stage, layer, then the
  // p.* pairs in the server's sorted overrides_flat order; encodeURIComponent with ','
  // kept literal). Deliberate two-place duplication so the URL needs no round trip.
  function enc(v) {
    return encodeURIComponent(String(v)).replace(/%2C/g, ',');
  }
  function query(v) {
    var parts = [
      'seed=' + enc(v.seed),
      'k=' + enc(v.k),
      'stage=' + enc(v.stage),
      'layer=' + enc(v.layer)
    ];
    state.overrides_flat.forEach(function (kv) {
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
  function field(labelText, control) {
    var label = el('label', 'field');
    label.appendChild(el('span', 'field-name', labelText));
    label.appendChild(control);
    panel.appendChild(label);
    return control;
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

  var steps = el('div', 'steps');
  var prevButton = steps.appendChild(el('button', null, 'Previous stage'));
  var nextButton = steps.appendChild(el('button', null, 'Next stage'));
  prevButton.type = 'button';
  nextButton.type = 'button';
  panel.appendChild(steps);

  var info = el('dl', 'info');
  panel.appendChild(info);
  var status = panel.appendChild(el('p', 'status'));

  function fillLayers() {
    while (layerSelect.firstChild) layerSelect.removeChild(layerSelect.firstChild);
    stages[stageIndex(view.stage)].layers.forEach(function (l) {
      layerSelect.appendChild(el('option', null, l.name)).value = l.name;
    });
    layerSelect.value = view.layer;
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

  // Stage and layer share the domain size, so swapping the image keeps pan and zoom.
  function showView() {
    var q = query(view);
    status.textContent = '';
    overlay.setUrl('/map.png?' + q);
    history.replaceState(null, '', '/?' + q);
    stageSelect.value = view.stage;
    fillLayers();
    showInfo();
  }

  function setStage(name) {
    view.stage = name;
    view.layer = stages[stageIndex(name)].layers[0].name;
    showView();
  }

  stageSelect.addEventListener('change', function () {
    setStage(stageSelect.value);
  });
  layerSelect.addEventListener('change', function () {
    view.layer = layerSelect.value;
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

  // Seed or k changes the domain size, so load a fresh page.
  function reload() {
    location.assign('/?' + query({
      seed: seedInput.value.trim(),
      k: kInput.value.replace(/\s+/g, ''),
      stage: view.stage,
      layer: view.layer
    }));
  }
  seedInput.addEventListener('change', reload);
  kInput.addEventListener('change', reload);

  overlay.on('error', function () {
    status.textContent = 'Map image failed to load.';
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
  showInfo();
  // Keep the address bar on the canonical URL for the current view.
  history.replaceState(null, '', state.page_url);
})();

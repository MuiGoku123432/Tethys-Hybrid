// Tethys viewer: one stage layer as a full-domain image in a Leaflet CRS.Simple map
// (D-14). The page state is the JSON twin, embedded in #state by the server.
(function () {
  'use strict';

  var state = JSON.parse(document.getElementById('state').textContent);
  var W = state.width;
  var H = state.height;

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
  L.imageOverlay(state.map_url, bounds, { className: 'pixelated' }).addTo(map);
  map.fitBounds(bounds);
})();

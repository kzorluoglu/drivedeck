// Test drive: without GPS (desktop, VM) the car drives the active route by itself. It starts at the
// middle of the map, follows the route at its average speed, slows down before bends and turns and
// stops at the destination. Positions go through the same path as real GPS fixes (core.gpsFix), so
// navigation, speed, driving lock and the 3D car all react as on the road.
(function () {
  'use strict';

  const { state, toast, t } = window.core;
  const TICK_MS = 250;
  const ACCEL = 2.2; // m/s²
  const BRAKE = 3.0;
  const LOOK_AHEAD_M = 45;

  let timer = null;
  let pos = null;
  let heading = 0;
  let speed = 0; // m/s
  let coords = null;
  let seg = 0;
  let along = 0;

  const toRad = (d) => (d * Math.PI) / 180;
  function metres(a, b) {
    const cos = Math.cos(toRad(a[0]));
    return Math.hypot(b[0] - a[0], (b[1] - a[1]) * cos) * 111320;
  }
  function bearing(a, b) {
    const y = (b[1] - a[1]) * Math.cos(toRad(a[0]));
    return ((Math.atan2(y, b[0] - a[0]) * 180) / Math.PI + 360) % 360;
  }
  const turn = (a, b) => Math.abs(((b - a + 540) % 360) - 180);

  function nearestIndex(list, p) {
    let best = 0;
    list.forEach((c, i) => {
      if (metres(c, p) < metres(list[best], p)) best = i;
    });
    return Math.min(best, list.length - 2);
  }

  // heading of the route a bit ahead, to see bends coming
  function headingAhead(distance) {
    let i = seg;
    let left = distance + along;
    while (i < coords.length - 2 && left > metres(coords[i], coords[i + 1])) {
      left -= metres(coords[i], coords[i + 1]);
      i++;
    }
    return bearing(coords[i], coords[i + 1]);
  }

  function emit() {
    window.core.gpsFix({
      coords: { latitude: pos[0], longitude: pos[1], heading, speed, accuracy: 5, altitude: null },
      timestamp: Date.now(),
    });
  }

  function tick() {
    const dt = TICK_MS / 1000;
    const route = window.core.nav && window.core.nav.route();
    if ((route && route.coords) !== coords) {
      // new route or a reroute: continue from the closest point of it
      coords = route ? route.coords : null;
      along = 0;
      seg = coords ? nearestIndex(coords, pos) : 0;
    }

    let target = 0;
    if (coords && seg < coords.length - 1) {
      const cruise = Math.min(110, Math.max(30, (route.distance / route.duration) * 3.6 * 1.1)) / 3.6;
      const bend = turn(bearing(coords[seg], coords[seg + 1]), headingAhead(LOOK_AHEAD_M));
      target = bend > 70 ? 15 / 3.6 : bend > 30 ? 28 / 3.6 : cruise;
    }
    speed += Math.max(-BRAKE * dt, Math.min(ACCEL * dt, target - speed));
    speed = Math.max(0, speed);

    let step = speed * dt;
    while (coords && step > 0 && seg < coords.length - 1) {
      const length = metres(coords[seg], coords[seg + 1]);
      if (along + step < length) {
        along += step;
        step = 0;
      } else {
        step -= length - along;
        seg++;
        along = 0;
      }
    }
    if (coords && seg < coords.length - 1) {
      const a = coords[seg];
      const b = coords[seg + 1];
      const k = along / Math.max(0.01, metres(a, b));
      pos = [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k];
      heading = bearing(a, b);
    } else if (coords) {
      pos = coords[coords.length - 1].slice();
      speed = 0;
    }
    emit();
  }

  function start() {
    if (timer) return;
    const known = window.core.nav && window.core.nav.position();
    const center = window.core.map.getCenter();
    pos = known ? known.slice() : [center.lat, center.lng];
    speed = 0;
    coords = null;
    timer = setInterval(tick, TICK_MS);
    tick();
    document.getElementById('gps-state').textContent = t('Testfahrt');
    toast(t('Testfahrt an: Ziel suchen und Navigation starten'));
  }

  function stop() {
    clearInterval(timer);
    timer = null;
    speed = 0;
    if (pos) emit();
    document.getElementById('gps-state').textContent = 'GPS';
  }

  window.core.simulation = {
    start,
    stop,
    active: () => Boolean(timer),
  };

  // a switch in the controls (Steuerung): data-toggle="simulate"
  state.simulate = false;
})();

/* global THREE */
// The car on the screen: no real car, a shape of points and thin lines, like a hologram. Made here in
// code (no model file): a fastback body from smooth side and top profiles, scissor doors that swing
// up, wheels as rings that turn. It faces +x, the axles run along z, 4.8 m long.
(function () {
  'use strict';

  const LENGTH = 4.8;
  const ALONG = 84; // sections from the rear to the front
  const AROUND = 52; // points around each section
  const RING_EVERY = 4; // every 4th section drawn as a ring
  const LINE_EVERY = 4; // every 4th point around drawn as a line along the body
  const WHEEL_X = [1.48, -1.5];
  const WHEEL_R = 0.37;
  const WHEEL_Z = 0.84;
  const DOOR_FROM = -0.72; // door from x ... to x
  const DOOR_TO = 0.86;
  const BELT = 0.98; // height of the window line

  // profiles as [x, value] knots, interpolated smoothly
  const TOP = [[-2.4, 0.8], [-2.28, 0.98], [-1.7, 1.1], [-0.5, 1.4], [0.35, 1.4], [1.15, 1.03], [1.85, 0.87], [2.4, 0.64]];
  const BOTTOM = [[-2.4, 0.46], [-2.22, 0.3], [-1.9, 0.25], [1.95, 0.25], [2.3, 0.32], [2.4, 0.46]];
  const HALF_WIDTH = [[-2.4, 0.6], [-2.22, 0.86], [-1.6, 0.96], [1.3, 0.96], [2.05, 0.9], [2.4, 0.62]];

  function profile(knots, x) {
    for (let i = 0; i < knots.length - 1; i++) {
      const [x0, y0] = knots[i];
      const [x1, y1] = knots[i + 1];
      if (x <= x1) {
        const t = Math.max(0, (x - x0) / (x1 - x0));
        const s = t * t * (3 - 2 * t); // smoothstep, no corners between knots
        return y0 + (y1 - y0) * s;
      }
    }
    return knots[knots.length - 1][1];
  }

  // superellipse: between an ellipse and a rounded box
  const curve = (v, n) => Math.sign(v) * Math.pow(Math.abs(v), 2 / n);

  function point(x, theta) {
    const top = profile(TOP, x);
    const bottom = profile(BOTTOM, x);
    const half = profile(HALF_WIDTH, x);
    const yc = (top + bottom) / 2;
    const y = yc + ((top - bottom) / 2) * curve(Math.sin(theta), 3);
    let z = half * curve(Math.cos(theta), 3.2);
    // the cabin leans in above the window line
    if (y > BELT) {
      const k = Math.min(1, (y - BELT) / Math.max(0.01, top - BELT));
      z *= 1 - 0.3 * k * k;
    }
    return new THREE.Vector3(x, y, z);
  }

  function inWheelArch(p) {
    return Math.abs(p.z) > 0.45 && WHEEL_X.some((wx) => Math.hypot(p.x - wx, p.y - WHEEL_R) < WHEEL_R + 0.09);
  }

  // which door a point belongs to: 1 right (+z), -1 left, 0 none
  function doorSide(p, theta) {
    if (p.x < DOOR_FROM || p.x > DOOR_TO || p.y < 0.34) {
      return 0;
    }
    const c = Math.cos(theta);
    const s = Math.sin(theta);
    // the side from the sill up to the roof edge, not the roof itself
    if (Math.abs(c) < 0.32 && s > 0) {
      return 0;
    }
    if (Math.abs(c) < 0.2) {
      return 0;
    }
    return c > 0 ? 1 : -1;
  }

  function makeMaterials() {
    return {
      points: Object.assign(
        new THREE.PointsMaterial({ size: 0.05, transparent: true, opacity: 0.55, depthWrite: false, blending: THREE.AdditiveBlending }),
        { name: 'holo' },
      ),
      lines: Object.assign(
        new THREE.LineBasicMaterial({ transparent: true, opacity: 0.2, depthWrite: false, blending: THREE.AdditiveBlending }),
        { name: 'holo' },
      ),
      front: new THREE.LineBasicMaterial({ color: 0xffffff, transparent: true, opacity: 0.95 }),
      rear: new THREE.LineBasicMaterial({ color: 0xff3040, transparent: true, opacity: 0.95 }),
    };
  }

  function pointsOf(list, material, origin) {
    const geometry = new THREE.BufferGeometry().setFromPoints(list.map((p) => p.clone().sub(origin)));
    return new THREE.Points(geometry, material);
  }

  function linesOf(pairs, material, origin) {
    const flat = [];
    pairs.forEach(([a, b]) => flat.push(a.clone().sub(origin), b.clone().sub(origin)));
    return new THREE.LineSegments(new THREE.BufferGeometry().setFromPoints(flat), material);
  }

  window.buildHoloCar = function () {
    const m = makeMaterials();
    const root = new THREE.Group();

    // grid of points, with the door they belong to (or none) and whether they are left out
    const grid = [];
    for (let i = 0; i <= ALONG; i++) {
      const x = -LENGTH / 2 + (LENGTH * i) / ALONG;
      const row = [];
      for (let j = 0; j < AROUND; j++) {
        const theta = (2 * Math.PI * j) / AROUND;
        const p = point(x, theta);
        row.push({ p, door: doorSide(p, theta), skip: inWheelArch(p) || (p.y < 0.3 && Math.abs(p.z) < 0.7) });
      }
      grid.push(row);
    }

    const body = { points: [], lines: [] };
    const doors = { 1: { points: [], lines: [] }, '-1': { points: [], lines: [] } };
    const bucket = (a, b) => {
      const door = b ? (a.door === b.door ? a.door : 0) : a.door;
      return door ? doors[door] : body;
    };

    grid.forEach((row, i) => {
      row.forEach((cell, j) => {
        if (cell.skip) {
          return;
        }
        bucket(cell).points.push(cell.p);
        const around = row[(j + 1) % AROUND];
        if (i % RING_EVERY === 0 && !around.skip) {
          bucket(cell, around).lines.push([cell.p, around.p]);
        }
        const next = grid[i + 1] && grid[i + 1][j];
        if (next && j % LINE_EVERY === 0 && !next.skip) {
          // a line that crosses the door edge belongs to neither, it is left out so doors come off cleanly
          if (cell.door === next.door) {
            bucket(cell, next).lines.push([cell.p, next.p]);
          }
        }
      });
    });

    const origin = new THREE.Vector3();
    root.add(pointsOf(body.points, m.points, origin), linesOf(body.lines, m.lines, origin));

    // Scissor doors: hinged at the front edge, they swing up. car3d.js turns door nodes about their
    // local x axis, so the node is turned to put local x across the car.
    [1, -1].forEach((side) => {
      const hinge = new THREE.Vector3(DOOR_TO, 1.0, side * 0.9);
      const node = new THREE.Group();
      node.name = side > 0 ? 'door-right' : 'door-left';
      node.position.copy(hinge);
      node.rotation.y = Math.PI / 2;
      const inner = new THREE.Group();
      inner.rotation.y = -Math.PI / 2;
      inner.add(pointsOf(doors[side].points, m.points, hinge), linesOf(doors[side].lines, m.lines, hinge));
      node.add(inner);
      root.add(node);
    });

    // light bars across the front and the rear
    const bar = (x, y, material) => {
      const pairs = [];
      const steps = 24;
      for (let k = 0; k < steps; k++) {
        const a = (k / steps) * 2 - 1;
        const b = ((k + 1) / steps) * 2 - 1;
        const half = profile(HALF_WIDTH, x) * 0.92;
        pairs.push([new THREE.Vector3(x, y, a * half), new THREE.Vector3(x, y, b * half)]);
      }
      return linesOf(pairs, material, origin);
    };
    root.add(bar(2.36, 0.7, m.front), bar(-2.36, 0.88, m.rear));

    // wheels: tyre rings and spokes, so the turning is visible
    WHEEL_X.forEach((wx, front) => {
      [1, -1].forEach((side) => {
        const wheel = new THREE.Group();
        wheel.name = `wheel-${front === 0 ? 'front' : 'back'}-${side > 0 ? 'right' : 'left'}`;
        wheel.position.set(wx, WHEEL_R, side * WHEEL_Z);
        const ring = [];
        const pts = [];
        const n = 40;
        [-0.11, 0.11].forEach((dz) => {
          for (let k = 0; k < n; k++) {
            const a = (2 * Math.PI * k) / n;
            const b = (2 * Math.PI * (k + 1)) / n;
            const pa = new THREE.Vector3(Math.cos(a) * WHEEL_R, Math.sin(a) * WHEEL_R, dz);
            ring.push([pa, new THREE.Vector3(Math.cos(b) * WHEEL_R, Math.sin(b) * WHEEL_R, dz)]);
            pts.push(pa);
          }
        });
        for (let k = 0; k < 5; k++) {
          const a = (2 * Math.PI * k) / 5;
          ring.push([
            new THREE.Vector3(0, 0, side * 0.11),
            new THREE.Vector3(Math.cos(a) * WHEEL_R * 0.72, Math.sin(a) * WHEEL_R * 0.72, side * 0.11),
          ]);
        }
        wheel.add(linesOf(ring, m.lines, origin), pointsOf(pts, m.points, origin));
        root.add(wheel);
      });
    });

    return root;
  };
})();

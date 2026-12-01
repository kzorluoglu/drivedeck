/* global THREE */
// The car on the screen: no real car, a shape of points and thin lines, like a hologram. Made here in
// code (no model file): a fastback body from smooth side and top profiles, scissor doors that swing
// up, wheels as rings that turn. It faces +x, the axles run along z, 4.8 m long.
(function () {
  'use strict';

  const LENGTH = 4.8;
  const ALONG = 84; // sections from the rear to the front
  const AROUND = 52; // points around each section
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

  // Shaders: car3d.js sets uTime, uScan (x of the light band that sweeps over the car), uBuild (0 to
  // 1 while the car appears) and uColor. Points twinkle, everything lights up in the scan band, and
  // while building the car rises from below, rear first.
  const COMMON = `
    uniform float uTime;
    uniform float uScan;
    uniform float uBuild;
    varying float vBright;
    varying float vAlpha;
    float built(float x) {
      return clamp(uBuild * 1.7 - (x + 2.6) / 5.2 * 0.7, 0.0, 1.0);
    }
    float scanAt(float x) {
      float d = (x - uScan) * 2.2;
      return exp(-d * d);
    }
  `;

  const POINT_VERTEX = `${COMMON}
    uniform float uSize;
    attribute float aPhase;
    void main() {
      vec4 world = modelMatrix * vec4(position, 1.0);
      float k = built(world.x);
      world.y -= (1.0 - k) * (1.0 - k) * 1.6;
      vec4 mv = viewMatrix * world;
      gl_Position = projectionMatrix * mv;
      float scan = scanAt(world.x);
      float twinkle = 0.5 + 0.5 * sin(uTime * 2.3 + aPhase * 6.2831);
      vBright = 0.45 + 0.35 * twinkle + 1.8 * scan;
      vAlpha = k;
      gl_PointSize = uSize * (1.0 + scan) * (420.0 / -mv.z);
    }
  `;

  const POINT_FRAGMENT = `
    uniform vec3 uColor;
    varying float vBright;
    varying float vAlpha;
    void main() {
      float d = length(gl_PointCoord - 0.5);
      if (d > 0.5) discard;
      float soft = smoothstep(0.5, 0.05, d);
      gl_FragColor = vec4(uColor * vBright, soft * vAlpha * 0.85);
    }
  `;

  const LINE_VERTEX = `${COMMON}
    uniform float uBase;
    void main() {
      vec4 world = modelMatrix * vec4(position, 1.0);
      float k = built(world.x);
      world.y -= (1.0 - k) * (1.0 - k) * 1.6;
      gl_Position = projectionMatrix * viewMatrix * world;
      vBright = uBase + 1.4 * scanAt(world.x);
      vAlpha = k;
    }
  `;

  const LINE_FRAGMENT = `
    uniform vec3 uColor;
    uniform float uAlpha;
    varying float vBright;
    varying float vAlpha;
    void main() {
      gl_FragColor = vec4(uColor * vBright, vAlpha * uAlpha);
    }
  `;

  // x-ray look: surfaces are clear where you look straight at them and glow at their edges
  const GHOST_VERTEX = `${COMMON}
    varying float vFresnel;
    void main() {
      vec4 world = modelMatrix * vec4(position, 1.0);
      float k = built(world.x);
      world.y -= (1.0 - k) * (1.0 - k) * 1.6;
      vec4 mv = viewMatrix * world;
      gl_Position = projectionMatrix * mv;
      vec3 n = normalize(normalMatrix * normal);
      vFresnel = 1.0 - abs(dot(n, normalize(-mv.xyz)));
      vBright = scanAt(world.x);
      vAlpha = k;
    }
  `;

  const GHOST_FRAGMENT = `
    uniform vec3 uColor;
    uniform float uBase;
    uniform float uEdge;
    varying float vFresnel;
    varying float vBright;
    varying float vAlpha;
    void main() {
      float f = pow(vFresnel, 2.2);
      float a = (uBase + uEdge * f + 0.12 * vBright) * vAlpha;
      gl_FragColor = vec4(uColor * (0.6 + 1.1 * f + 0.7 * vBright), a);
    }
  `;

  function uniforms(extra) {
    return {
      uTime: { value: 0 },
      uScan: { value: -10 },
      uBuild: { value: 1 },
      uColor: { value: new THREE.Color(0x3aa8ff) },
      ...extra,
    };
  }

  function shader(vertexShader, fragmentShader, extra) {
    return Object.assign(
      new THREE.ShaderMaterial({
        uniforms: uniforms(extra),
        vertexShader,
        fragmentShader,
        transparent: true,
        depthWrite: false,
        blending: THREE.AdditiveBlending,
      }),
      { name: 'holo' },
    );
  }

  function ghost(base, edge) {
    const material = shader(GHOST_VERTEX, GHOST_FRAGMENT, { uBase: { value: base }, uEdge: { value: edge } });
    material.side = THREE.DoubleSide;
    return material;
  }

  // lights get their own materials, car3d.js finds them by name and sets their opacity
  function light(name, color) {
    const material = new THREE.MeshBasicMaterial({ color, transparent: true, opacity: 0.12, depthWrite: false, blending: THREE.AdditiveBlending });
    material.name = name;
    return material;
  }

  function makeMaterials() {
    return {
      points: shader(POINT_VERTEX, POINT_FRAGMENT, { uSize: { value: 0.075 } }),
      lines: shader(LINE_VERTEX, LINE_FRAGMENT, { uBase: { value: 0.55 }, uAlpha: { value: 0.28 } }),
      // the lines that draw the shape: roof, shoulders, sills, a little brighter
      key: shader(LINE_VERTEX, LINE_FRAGMENT, { uBase: { value: 0.9 }, uAlpha: { value: 0.3 } }),
      floor: shader(LINE_VERTEX, LINE_FRAGMENT, { uBase: { value: 0.6 }, uAlpha: { value: 0.1 } }),
      shell: ghost(0.03, 0.9),
      // the parts inside look real: polished metal, dark metal, rubber, dark trim
      metal: Object.assign(new THREE.MeshStandardMaterial({ color: 0xc8d0da, metalness: 0.9, roughness: 0.28 }), { name: 'chrome' }),
      darkMetal: Object.assign(new THREE.MeshStandardMaterial({ color: 0x4d545e, metalness: 0.8, roughness: 0.45 }), { name: 'metal' }),
      rubber: Object.assign(new THREE.MeshStandardMaterial({ color: 0x0d0e10, metalness: 0, roughness: 0.9 }), { name: 'tyre' }),
      trim: Object.assign(new THREE.MeshStandardMaterial({ color: 0x111317, metalness: 0.05, roughness: 0.85 }), { name: 'trim' }),
      caliper: Object.assign(new THREE.MeshStandardMaterial({ color: 0xc0262b, metalness: 0.4, roughness: 0.35, emissive: 0x300000 }), { name: 'caliper' }),
      front: new THREE.LineBasicMaterial({ color: 0xffffff, transparent: true, opacity: 0.95 }),
      rear: new THREE.LineBasicMaterial({ color: 0xff3040, transparent: true, opacity: 0.95 }),
    };
  }

  function pointsOf(list, material, origin) {
    const geometry = new THREE.BufferGeometry().setFromPoints(list.map((p) => p.clone().sub(origin)));
    geometry.setAttribute('aPhase', new THREE.BufferAttribute(Float32Array.from(list, () => Math.random()), 1));
    return new THREE.Points(geometry, material);
  }

  function linesOf(pairs, material, origin) {
    const flat = [];
    pairs.forEach(([a, b]) => flat.push(a.clone().sub(origin), b.clone().sub(origin)));
    return new THREE.LineSegments(new THREE.BufferGeometry().setFromPoints(flat), material);
  }

  function box(material, w, h, d, x, y, z) {
    const mesh = new THREE.Mesh(new THREE.BoxGeometry(w, h, d), material);
    mesh.position.set(x, y, z);
    return mesh;
  }

  function cylinder(material, r, length, x, y, z, axis) {
    const mesh = new THREE.Mesh(new THREE.CylinderGeometry(r, r, length, 16), material);
    mesh.position.set(x, y, z);
    if (axis === 'z') mesh.rotation.x = Math.PI / 2;
    if (axis === 'x') mesh.rotation.z = Math.PI / 2;
    return mesh;
  }

  // brake caliper, does not turn with the wheel
  function caliperFor(m, wx, side) {
    const caliper = box(m.caliper, 0.1, 0.16, 0.06, wx + 0.12, WHEEL_R + 0.12, side * (WHEEL_Z - 0.05));
    caliper.rotation.z = -0.5;
    return caliper;
  }

  // a coil spring as a line helix around a shock absorber
  function spring(m, x, z) {
    const turns = 7;
    class Helix extends THREE.Curve {
      getPoint(t) {
        return new THREE.Vector3(x + Math.cos(t * turns * 2 * Math.PI) * 0.075, 0.45 + t * 0.45, z + Math.sin(t * turns * 2 * Math.PI) * 0.075);
      }
    }
    const group = new THREE.Group();
    group.add(new THREE.Mesh(new THREE.TubeGeometry(new Helix(), 140, 0.012, 6), m.metal), cylinder(m.darkMetal, 0.025, 0.55, x, 0.68, z));
    return group;
  }

  // what makes it look like a real car inside: chassis, battery, motors, suspension, seats, wheel
  function buildInside(m) {
    const g = new THREE.Group();
    // frame rails and the battery between the axles, like an electric car
    [-0.55, 0.55].forEach((z) => g.add(box(m.metal, 4.1, 0.07, 0.09, 0, 0.33, z)));
    g.add(box(m.darkMetal, 2.55, 0.11, 1.25, -0.02, 0.31, 0));
    // axles with a motor in the middle, front and rear, springs and wishbones at every wheel
    WHEEL_X.forEach((wx) => {
      g.add(cylinder(m.metal, 0.035, 1.5, wx, WHEEL_R, 0, 'z'));
      g.add(cylinder(m.darkMetal, 0.16, 0.42, wx, WHEEL_R + 0.02, 0, 'z'));
      [1, -1].forEach((side) => {
        g.add(spring(m, wx, side * 0.62));
        [-0.25, 0.25].forEach((dx) => {
          const from = new THREE.Vector3(wx + dx, 0.3, side * 0.45);
          const to = new THREE.Vector3(wx, 0.28, side * 0.72);
          const arm = new THREE.Mesh(new THREE.CylinderGeometry(0.018, 0.018, from.distanceTo(to), 8), m.metal);
          arm.position.copy(from).add(to).multiplyScalar(0.5);
          arm.quaternion.setFromUnitVectors(new THREE.Vector3(0, 1, 0), to.clone().sub(from).normalize());
          g.add(arm);
        });
      });
    });
    // seats: two in front, a bench behind
    [-0.38, 0.38].forEach((z) => {
      g.add(box(m.trim, 0.5, 0.12, 0.48, -0.05, 0.52, z));
      const back = box(m.trim, 0.12, 0.62, 0.46, -0.33, 0.86, z);
      back.rotation.z = 0.22;
      g.add(back, box(m.trim, 0.1, 0.16, 0.26, -0.43, 1.24, z));
    });
    g.add(box(m.trim, 0.5, 0.12, 1.2, -1.05, 0.5, 0));
    const bench = box(m.trim, 0.12, 0.55, 1.2, -1.32, 0.8, 0);
    bench.rotation.z = 0.25;
    g.add(bench);
    // dashboard, steering column and wheel on the left
    g.add(box(m.trim, 0.28, 0.14, 1.45, 0.82, 0.92, 0));
    g.add(cylinder(m.darkMetal, 0.02, 0.45, 0.62, 0.86, -0.38, 'x'));
    const steering = new THREE.Mesh(new THREE.TorusGeometry(0.18, 0.022, 8, 32), m.trim);
    steering.position.set(0.42, 0.9, -0.38);
    steering.rotation.y = Math.PI / 2;
    steering.rotation.x = 0.35;
    g.add(steering);
    return g;
  }

  // headlights, turn signals, brake lights, wipers; car3d.js switches them by name
  function buildLights() {
    const g = new THREE.Group();
    const head = light('light-head', 0xe9f6ff);
    [-0.5, 0.5].forEach((z) => g.add(box(head, 0.04, 0.05, 0.5, 2.31, 0.73, z)));
    const signalLeft = light('light-signal-left', 0xffa000);
    const signalRight = light('light-signal-right', 0xffa000);
    g.add(box(signalLeft, 0.05, 0.07, 0.16, 2.26, 0.66, -0.78), box(signalLeft, 0.05, 0.07, 0.14, -2.33, 0.86, -0.72));
    g.add(box(signalRight, 0.05, 0.07, 0.16, 2.26, 0.66, 0.78), box(signalRight, 0.05, 0.07, 0.14, -2.33, 0.86, 0.72));
    const brake = light('light-brake', 0xff2030);
    g.add(box(brake, 0.04, 0.06, 1.2, -2.36, 0.9, 0), box(brake, 0.04, 0.04, 0.5, -2.05, 1.08, 0));
    // wipers lie at the bottom of the windscreen and swing up across it
    [-0.55, 0.05].forEach((z, k) => {
      const pivot = new THREE.Group();
      pivot.name = k === 0 ? 'wiper-left' : 'wiper-right';
      pivot.position.set(1.1, 1.05, z);
      // the screen leans back; turned like this, local x is its normal, and car3d.js turns the
      // wiper about local x, so it stays on the glass
      pivot.rotation.z = 1.14;
      const arm = box(light('wiper', 0xdfe8f5), 0.015, 0.015, 0.62, 0, 0.02, 0.31);
      arm.material.opacity = 0.7;
      pivot.add(arm);
      g.add(pivot);
    });
    return g;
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

    const body = { key: [] };
    const doors = { 1: { key: [] }, '-1': { key: [] } };
    // a few lines that draw the shape: the shoulders and the roof centre, nothing else
    const KEY = new Set([6, 13, 20, 32, 46].map((j) => j % AROUND));
    const bucket = (a, b) => {
      const door = b ? (a.door === b.door ? a.door : 0) : a.door;
      return door ? doors[door] : body;
    };

    grid.forEach((row, i) => {
      row.forEach((cell, j) => {
        if (cell.skip) {
          return;
        }
        const next = grid[i + 1] && grid[i + 1][j];
        // a line that crosses the door edge belongs to neither, so doors come off cleanly
        if (next && KEY.has(j) && !next.skip && cell.door === next.door) {
          bucket(cell, next).key.push([cell.p, next.p]);
        }
      });
    });

    const origin = new THREE.Vector3();
    root.add(linesOf(body.key, m.key, origin));

    // the shell: a clear surface over the grid, one for the body and one per door
    const shells = { 0: [], 1: [], '-1': [] };
    for (let i = 0; i < ALONG; i++) {
      for (let j = 0; j < AROUND; j++) {
        const quad = [grid[i][j], grid[i][(j + 1) % AROUND], grid[i + 1][(j + 1) % AROUND], grid[i + 1][j]];
        if (quad.some((c) => c.skip)) {
          continue;
        }
        const door = quad.every((c) => c.door === quad[0].door) ? quad[0].door : 0;
        if (door === 0 && quad.some((c) => c.door)) {
          continue; // the gap around the door
        }
        shells[door].push([[i, j], [i, (j + 1) % AROUND], [i + 1, (j + 1) % AROUND], [i + 1, j]]);
      }
    }
    // shared vertices, so the normals are smooth and the glass has no facets
    const shellMesh = (quads, from) => {
      const index = new Map();
      const positions = [];
      const indices = [];
      const vertex = ([i, j]) => {
        const key = i * AROUND + j;
        if (!index.has(key)) {
          const p = grid[i][j].p;
          index.set(key, positions.length / 3);
          positions.push(p.x - from.x, p.y - from.y, p.z - from.z);
        }
        return index.get(key);
      };
      quads.forEach((quad) => {
        const [a, b, c, d] = quad.map(vertex);
        indices.push(a, b, c, a, c, d);
      });
      const geometry = new THREE.BufferGeometry();
      geometry.setAttribute('position', new THREE.Float32BufferAttribute(positions, 3));
      geometry.setIndex(indices);
      geometry.computeVertexNormals();
      return new THREE.Mesh(geometry, m.shell);
    };
    root.add(shellMesh(shells[0], origin));

    root.add(buildInside(m));
    root.add(buildLights());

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
      inner.add(
        shellMesh(shells[side], hinge),
        linesOf(doors[side].key, m.key, hinge),
      );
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
        // tyre, rim with five spokes and the brake disc behind it
        const tyre = new THREE.Mesh(new THREE.TorusGeometry(WHEEL_R - 0.1, 0.1, 14, 40), m.rubber);
        tyre.scale.z = 1.25;
        const rim = new THREE.Mesh(new THREE.CylinderGeometry(WHEEL_R - 0.17, WHEEL_R - 0.17, 0.04, 32, 1, true), m.metal);
        rim.rotation.x = Math.PI / 2;
        rim.position.z = side * 0.06;
        const hub = new THREE.Mesh(new THREE.CylinderGeometry(0.05, 0.05, 0.06, 16), m.metal);
        hub.rotation.x = Math.PI / 2;
        hub.position.z = side * 0.08;
        wheel.add(tyre, rim, hub);
        for (let k = 0; k < 5; k++) {
          const spoke = new THREE.Mesh(new THREE.BoxGeometry(0.035, WHEEL_R - 0.2, 0.025), m.metal);
          const a2 = (2 * Math.PI * k) / 5;
          spoke.position.set(Math.cos(a2) * (WHEEL_R - 0.2) / 2, Math.sin(a2) * (WHEEL_R - 0.2) / 2, side * 0.08);
          spoke.rotation.z = a2 - Math.PI / 2;
          wheel.add(spoke);
        }
        const disc = new THREE.Mesh(new THREE.CylinderGeometry(0.19, 0.19, 0.025, 28), m.darkMetal);
        disc.rotation.x = Math.PI / 2;
        disc.position.z = -side * 0.02;
        wheel.add(disc);
        wheel.userData.caliper = side;
        root.add(caliperFor(m, wx, side));
        root.add(wheel);
      });
    });

    // the platform: rings and spokes on the ground, like a hologram projector
    const floor = [];
    [3.0, 3.35, 3.7].forEach((r, ring) => {
      const n = 96;
      for (let k = 0; k < n; k++) {
        if (ring === 1 && k % 2) {
          continue; // the middle ring is dashed
        }
        const a = (2 * Math.PI * k) / n;
        const b = (2 * Math.PI * (k + 1)) / n;
        floor.push([
          new THREE.Vector3(Math.cos(a) * r, 0.01, Math.sin(a) * r * 0.62),
          new THREE.Vector3(Math.cos(b) * r, 0.01, Math.sin(b) * r * 0.62),
        ]);
      }
    });
    for (let k = 0; k < 48; k++) {
      const a = (2 * Math.PI * k) / 48;
      const inner = k % 4 === 0 ? 2.75 : 3.6;
      floor.push([
        new THREE.Vector3(Math.cos(a) * inner, 0.01, Math.sin(a) * inner * 0.62),
        new THREE.Vector3(Math.cos(a) * 3.8, 0.01, Math.sin(a) * 3.8 * 0.62),
      ]);
    }
    root.add(linesOf(floor, m.floor, origin));
    // size of the car itself, without the platform, for scaling and the glow
    root.userData.carSize = new THREE.Vector3(LENGTH, 1.4, 2 * profile(HALF_WIDTH, 0));
    root.userData.animated = true;

    return root;
  };
})();

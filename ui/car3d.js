/* global THREE */
(function () {
  'use strict';

  const DASH_SPACING = 5;
  const DASH_ROWS = 30;
  const DASH_ROWS_ECO = 14;
  const LANE_WIDTH = 3.8;
  const MAX_LANES = 6;
  const WHEEL_NAME = /^wheel-(front|back)-(left|right)$/;
  const DOOR_NAME = /^door-(left|right)$/;
  const DOOR_OPEN_RAD = 1.22;
  const AXES = { x: new THREE.Vector3(1, 0, 0), y: new THREE.Vector3(0, 1, 0), z: new THREE.Vector3(0, 0, 1) };

  // One car, and on purpose no real one: a hologram of points and lines (holocar.js).
  const CAR_TYPES = {
    holo: { label: 'DriveDeck', build: () => window.buildHoloCar(), length: 4.8, yaw: 0, spinAxis: 'z', spinSign: -1, paint: true, paintMaterial: 'holo' },
  };
  window.CAR_TYPES = CAR_TYPES;

  // colours of the hologram
  const PAINT_COLORS = {
    ice: { label: 'Eisblau', color: 0x3aa8ff },
    white: { label: 'Weiß', color: 0xe8eef8 },
    green: { label: 'Grün', color: 0x2ee69a },
    violet: { label: 'Violett', color: 0x9a7bff },
    amber: { label: 'Bernstein', color: 0xffa63d },
  };
  window.PAINT_COLORS = PAINT_COLORS;

  function toStandard(physical) {
    const standard = new THREE.MeshStandardMaterial();
    THREE.MeshStandardMaterial.prototype.copy.call(standard, physical);
    standard.type = 'MeshStandardMaterial';
    standard.defines = { STANDARD: '' };
    return standard;
  }

  /**
   * Soft dark ellipse under the car, cheaper than real shadow maps on the T-Box GPU.
   */
  function createGroundShadow() {
    const size = 128;
    const canvas = document.createElement('canvas');
    canvas.width = canvas.height = size;
    const ctx = canvas.getContext('2d');
    const gradient = ctx.createRadialGradient(size / 2, size / 2, 0, size / 2, size / 2, size / 2);
    // a soft glow under the hologram, tinted with its colour in setPaint
    gradient.addColorStop(0, 'rgba(255,255,255,0.34)');
    gradient.addColorStop(1, 'rgba(255,255,255,0)');
    ctx.fillStyle = gradient;
    ctx.fillRect(0, 0, size, size);

    const mesh = new THREE.Mesh(
      new THREE.PlaneGeometry(1, 1),
      new THREE.MeshBasicMaterial({ map: new THREE.CanvasTexture(canvas), transparent: true, depthWrite: false, blending: THREE.AdditiveBlending }),
    );
    mesh.rotation.x = -Math.PI / 2;
    mesh.position.y = 0.02;
    return mesh;
  }

  // eco trades sharpness for GPU time: no MSAA (fixed at creation), a smaller render buffer that the
  // browser scales up, and only the nearby dashes
  window.createCarScene = function (canvas, options) {
    const eco = Boolean(options && options.eco);
    const renderer = new THREE.WebGLRenderer({ canvas, antialias: !eco, alpha: true, powerPreference: 'low-power' });
    renderer.setPixelRatio(eco ? 0.65 : 1);
    renderer.outputEncoding = THREE.sRGBEncoding;
    renderer.toneMapping = THREE.ACESFilmicToneMapping;
    renderer.toneMappingExposure = 1.0;

    const scene = new THREE.Scene();
    // dark scene, the hologram car is the light in it
    scene.fog = new THREE.Fog(0x0b0c0f, 20, 60);

    const camera = new THREE.PerspectiveCamera(38, 1, 0.1, 200);

    scene.add(new THREE.HemisphereLight(0xffffff, 0x303038, 1.0));
    const sun = new THREE.DirectionalLight(0xffffff, 1.2);
    sun.position.set(-4, 8, 5);
    scene.add(sun);

    const road = new THREE.Mesh(
      new THREE.PlaneGeometry(400, 400),
      new THREE.MeshBasicMaterial({ color: 0x0b0c0f }),
    );
    road.rotation.x = -Math.PI / 2;
    scene.add(road);

    const lineMat = new THREE.MeshBasicMaterial({ color: 0x33363f });
    const dashGeo = new THREE.BoxGeometry(2, 0.01, 0.1);
    const edgeGeo = new THREE.BoxGeometry(400, 0.01, 0.1);
    const roadGroup = new THREE.Group();
    scene.add(roadGroup);
    let dashes = [];

    // lane dividers and road edges for a road with n lanes, the car stays in the middle of it
    function buildRoad(n) {
      roadGroup.clear();
      dashes = [];
      for (let k = 1; k < n; k++) {
        const z = (k - n / 2) * LANE_WIDTH;
        for (let i = 0; i < (eco ? DASH_ROWS_ECO : DASH_ROWS); i++) {
          const dash = new THREE.Mesh(dashGeo, lineMat);
          dash.position.set(0, 0.01, z);
          dash.userData.baseX = -20 + i * DASH_SPACING;
          roadGroup.add(dash);
          dashes.push(dash);
        }
      }
      [-1, 1].forEach((side) => {
        const edge = new THREE.Mesh(edgeGeo, lineMat);
        edge.position.set(0, 0.01, (side * n * LANE_WIDTH) / 2);
        roadGroup.add(edge);
      });
    }
    buildRoad(3);

    // Lane guidance: the lanes of the next junction ahead of the car, the usable ones lit up.
    // Schematic only, GPS cannot tell which lane the car is in.
    const hintGroup = new THREE.Group();
    scene.add(hintGroup);
    const LANE_ANGLE = {
      'sharp left': -135, left: -90, 'slight left': -45, straight: 0, 'slight right': 45, right: 90, 'sharp right': 135, uturn: 180,
    };

    function arrowTexture(indications, valid) {
      const canvas = document.createElement('canvas');
      canvas.width = 128;
      canvas.height = 256;
      const ctx = canvas.getContext('2d');
      ctx.fillStyle = valid ? '#ffffff' : 'rgba(255,255,255,0.45)';
      indications.filter((i) => LANE_ANGLE[i] !== undefined).forEach((i) => {
        ctx.save();
        ctx.translate(64, 150);
        ctx.rotate((LANE_ANGLE[i] * Math.PI) / 180);
        ctx.beginPath();
        ctx.moveTo(0, -95);
        ctx.lineTo(42, -40);
        ctx.lineTo(13, -40);
        ctx.lineTo(13, 80);
        ctx.lineTo(-13, 80);
        ctx.lineTo(-13, -40);
        ctx.lineTo(-42, -40);
        ctx.closePath();
        ctx.fill();
        ctx.restore();
      });
      return new THREE.CanvasTexture(canvas);
    }

    function setLanes(lanes) {
      hintGroup.children.slice().forEach((child) => {
        hintGroup.remove(child);
        child.traverse((node) => {
          if (node.material) {
            node.material.map && node.material.map.dispose();
            node.material.dispose();
          }
        });
      });
      const n = lanes ? Math.min(lanes.length, MAX_LANES) : 3;
      buildRoad(n);
      if (lanes) {
        lanes.slice(0, MAX_LANES).forEach((lane, k) => {
          const z = (k + 0.5 - n / 2) * LANE_WIDTH;
          if (lane.valid) {
            const strip = new THREE.Mesh(
              new THREE.PlaneGeometry(40, LANE_WIDTH - 0.5),
              new THREE.MeshBasicMaterial({ color: 0x3e6ae1, transparent: true, opacity: 0.4, depthWrite: false }),
            );
            strip.rotation.x = -Math.PI / 2;
            strip.position.set(24, 0.015, z);
            hintGroup.add(strip);
          }
          // canvas up is the driving direction, canvas right is the right-hand side
          const decal = new THREE.Mesh(
            new THREE.PlaneGeometry(2.2, 4.4),
            new THREE.MeshBasicMaterial({ map: arrowTexture(lane.indications, lane.valid), transparent: true, depthWrite: false }),
          );
          decal.rotation.x = -Math.PI / 2;
          const holder = new THREE.Group();
          holder.rotation.y = -Math.PI / 2;
          holder.position.set(11, 0.03, z);
          holder.add(decal);
          hintGroup.add(holder);
        });
      }
      dirty = true;
    }

    const shadow = createGroundShadow();
    scene.add(shadow);

    // Studio HDRI (Poly Haven, CC0) for reflections. It is not set as scene.environment, because
    // sampling it costs a lot per pixel on the T-Box GPU: only reflective materials get it, the
    // road, tyres, plastics and interior are lit by the lights alone.
    let envMap = null;
    const pmrem = new THREE.PMREMGenerator(renderer);
    new THREE.RGBELoader().load('env/studio.hdr', (hdr) => {
      envMap = pmrem.fromEquirectangular(hdr).texture;
      hdr.dispose();
      pmrem.dispose();
      if (car) {
        applyEnvMap(car.group);
      }
      dirty = true;
    });

    function isReflective(material) {
      return material.metalness >= 0.3 || material.transparent || /paint|body|glass|chrome|rim|light|spoke/i.test(material.name);
    }

    function applyEnvMap(root) {
      root.traverse((node) => {
        if (node.isMesh && isReflective(node.material) && node.material.envMap !== envMap) {
          node.material.envMap = envMap;
          node.material.needsUpdate = true;
        }
      });
    }

    const loader = new THREE.GLTFLoader();
    loader.setMeshoptDecoder(window.MeshoptDecoder);
    const sources = {};
    let car = null;
    let loadToken = 0;

    function loadSource(file) {
      if (typeof file === 'function') {
        if (!sources.built) {
          sources.built = Promise.resolve(file());
        }
        return sources.built;
      }
      if (!sources[file]) {
        sources[file] = new Promise((resolve, reject) => {
          loader.load(`models/${file}`, (gltf) => resolve(gltf.scene), undefined, reject);
        });
      }
      return sources[file];
    }

    /**
     * Loads the displayed car, the scene drives along +x.
     */
    function setType(key) {
      const type = CAR_TYPES[key] || CAR_TYPES.holo;
      const token = ++loadToken;
      return loadSource(type.build || type.file).then((source) => {
        if (token !== loadToken) {
          return;
        }
        const model = source.clone(true);
        const raw = source.userData.carSize || new THREE.Box3().setFromObject(model).getSize(new THREE.Vector3());
        model.scale.setScalar(type.length / Math.max(raw.x, raw.z));
        model.rotation.y = type.yaw;

        // Clearcoat and specular turn materials into MeshPhysicalMaterial, whose shader is too
        // expensive for the T-Box GPU on a detailed model, so everything renders as standard PBR.
        // The paint gets its own material so recolouring never touches the cached model.
        const paint = [];
        model.traverse((node) => {
          if (!node.isMesh && !node.isPoints && !node.isLine) {
            return;
          }
          if (node.material.isMeshPhysicalMaterial) {
            node.material = toStandard(node.material);
          } else if (node.material.name === (type.paintMaterial || 'paint')) {
            node.material = node.material.clone();
          }
          if (node.material.name === (type.paintMaterial || 'paint')) {
            paint.push(node.material);
          }
        });

        applyEnvMap(model);

        const group = new THREE.Group();
        group.add(model);
        group.updateMatrixWorld(true);
        const box = new THREE.Box3().setFromObject(model);
        const center = box.getCenter(new THREE.Vector3());
        model.position.set(-center.x, -box.min.y, -center.z);

        // spin and swing are applied on top of each node's own rest rotation
        const wheels = [];
        const doors = [];
        model.traverse((node) => {
          if (WHEEL_NAME.test(node.name)) {
            node.userData.rest = node.quaternion.clone();
            wheels.push(node);
          } else if (DOOR_NAME.test(node.name)) {
            node.userData.rest = node.quaternion.clone();
            doors.push(node);
          }
        });
        let radius = 0.35;
        if (wheels.length) {
          group.updateMatrixWorld(true);
          radius = new THREE.Box3().setFromObject(wheels[0]).getSize(new THREE.Vector3()).y / 2;
        }

        const size = source.userData.carSize ? source.userData.carSize.clone().multiplyScalar(model.scale.x) : box.getSize(new THREE.Vector3());
        shadow.scale.set(size.x * 1.25, size.z * 1.6, 1);

        if (car) {
          scene.remove(car.group);
        }
        // lights and wipers of the hologram, found by name
        const lights = { head: [], signalLeft: [], signalRight: [], brake: [] };
        const wipers = [];
        const names = { 'light-head': 'head', 'light-signal-left': 'signalLeft', 'light-signal-right': 'signalRight', 'light-brake': 'brake' };
        model.traverse((node) => {
          if (node.material && names[node.material.name] && !lights[names[node.material.name]].includes(node.material)) {
            lights[names[node.material.name]].push(node.material);
          }
          if (/^wiper-/.test(node.name)) {
            node.userData.rest = node.quaternion.clone();
            wipers.push(node);
          }
        });
        car = {
          group, wheels, doors, radius, type, paint, lights, wipers,
          angle: 0, door: 0, wipe: 0, brakeHold: 0, lastSpeed: 0,
          animated: Boolean(source.userData.animated), born: performance.now(),
        };
        setPaint(paintKey);
        scene.add(group);
        dirty = true;
      });
    }

    let paintKey = 'ice';

    function setPaint(key) {
      paintKey = PAINT_COLORS[key] ? key : 'ice';
      if (car) {
        car.paint.forEach((material) => {
          (material.uniforms ? material.uniforms.uColor.value : material.color).setHex(PAINT_COLORS[paintKey].color);
        });
      }
      shadow.material.color.setHex(PAINT_COLORS[paintKey].color);
      dirty = true;
    }

    // Turn signals blink at 1.5 Hz, brake lights come on while slowing down (and stay a moment),
    // headlights glow when on, wipers sweep across the screen and back.
    const wipeAxis = new THREE.Vector3(1, 0, 0);
    const wipeTurn = new THREE.Quaternion();
    function updateLights(c, state, seconds, dt) {
      const set = (list, opacity) => list.forEach((m) => {
        m.opacity = opacity;
      });
      const blink = Math.floor(seconds * 3) % 2 === 0;
      set(c.lights.signalLeft, (state.turn === 'left' || state.turn === 'both') && blink ? 1 : 0.1);
      set(c.lights.signalRight, (state.turn === 'right' || state.turn === 'both') && blink ? 1 : 0.1);
      if (state.speed < c.lastSpeed - 0.05) {
        c.brakeHold = 0.8;
      }
      c.brakeHold = Math.max(0, c.brakeHold - dt);
      c.lastSpeed = state.speed;
      set(c.lights.brake, c.brakeHold > 0 ? 1 : state.headlights ? 0.4 : 0.15);
      set(c.lights.head, state.headlights ? 1 : 0.15);
      if (state.wipers || c.wipe > 0.01) {
        // one sweep up and down in 1.4 s, the last sweep finishes when switched off
        const phase = (seconds % 1.4) / 1.4;
        const target = state.wipers ? Math.sin(phase * Math.PI) : 0;
        c.wipe = state.wipers ? target : Math.max(0, c.wipe - dt * 2);
        c.wipers.forEach((w, k) => {
          wipeTurn.setFromAxisAngle(wipeAxis, -c.wipe * (k === 0 ? 1.55 : 1.45));
          w.quaternion.copy(w.userData.rest).multiply(wipeTurn);
        });
      }
    }

    const parkedPos = new THREE.Vector3();
    const drivePos = new THREE.Vector3(-11.5, 5.2, 0);
    const parkedTarget = new THREE.Vector3(0, 1.5, 0);
    const driveTarget = new THREE.Vector3(6, 0.2, 0);
    const camTarget = new THREE.Vector3();

    const spin = new THREE.Quaternion();
    let roadOffset = 0;
    let driveBlend = 0;
    let holoClock = 0;
    // the scene is static unless something moves, so frames are only drawn when this is set
    let dirty = true;

    // Touch and mouse: drag turns the car (left/right) and the view (up/down), pinch or the wheel
    // zooms, a double tap goes back to the start view. Only while parked, driving has its own camera.
    const HOME_VIEW = { yaw: 0.6, pitch: 0.25, dist: 10.85 };
    const view = { ...HOME_VIEW };
    const pointers = new Map();
    let pinch = null;
    let lastTap = 0;
    const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));
    const pinchDistance = () => {
      const [a, b] = [...pointers.values()];
      return Math.hypot(a.x - b.x, a.y - b.y) || 1;
    };
    canvas.style.touchAction = 'none';
    canvas.addEventListener('pointerdown', (e) => {
      canvas.setPointerCapture(e.pointerId);
      pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
      if (pointers.size === 2) {
        pinch = { start: pinchDistance(), dist: view.dist };
      }
      const now = performance.now();
      if (pointers.size === 1 && now - lastTap < 300) {
        Object.assign(view, HOME_VIEW);
        dirty = true;
      }
      lastTap = now;
    });
    canvas.addEventListener('pointermove', (e) => {
      const last = pointers.get(e.pointerId);
      if (!last) {
        return;
      }
      const dx = e.clientX - last.x;
      const dy = e.clientY - last.y;
      pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
      if (pointers.size === 1) {
        view.yaw += dx * 0.008;
        view.pitch = clamp(view.pitch + dy * 0.005, 0.02, 1.35);
      } else if (pinch) {
        view.dist = clamp((pinch.dist * pinch.start) / pinchDistance(), 6, 20);
      }
      dirty = true;
    });
    const release = (e) => {
      pointers.delete(e.pointerId);
      if (pointers.size < 2) {
        pinch = null;
      }
    };
    canvas.addEventListener('pointerup', release);
    canvas.addEventListener('pointercancel', release);
    canvas.addEventListener(
      'wheel',
      (e) => {
        e.preventDefault();
        view.dist = clamp(view.dist * (1 + e.deltaY * 0.001), 6, 20);
        dirty = true;
      },
      { passive: false },
    );

    function resize() {
      const w = canvas.clientWidth;
      const h = canvas.clientHeight;
      const ratio = renderer.getPixelRatio();
      if (canvas.width !== Math.floor(w * ratio) || canvas.height !== Math.floor(h * ratio)) {
        renderer.setSize(w, h, false);
        camera.aspect = w / h;
        camera.updateProjectionMatrix();
        dirty = true;
      }
    }

    // handle for live profiling through chrome://inspect
    window.__car3d = { renderer, scene, camera, getCar: () => car };

    return {
      setType,
      setPaint,
      setLanes,
      hasDoors() {
        return Boolean(car && car.doors.length);
      },
      render(dt, state) {
        resize();
        const doorTarget = state.doorsOpen ? 1 : 0;
        const settled = Math.abs((state.speed > 2 && !state.orbit ? 1 : 0) - driveBlend) < 0.002;
        const animating = state.speed > 0.1 || state.orbit || !settled || (car && car.door !== doorTarget);
        // the hologram lives (scan light, twinkle, lights), at most 30 frames a second (15 when saving)
        holoClock += dt;
        if (car && car.animated) {
          if (!dirty && !animating && holoClock < (eco ? 1 / 15 : 1 / 30)) {
            return;
          }
          const seconds = (performance.now() - car.born) / 1000;
          const phase = (seconds % 4.5) / 4.5;
          const sweep = Math.min(1, phase / 0.6);
          const scan = phase < 0.6 ? 3.2 - 6.4 * sweep * sweep * (3 - 2 * sweep) : -10;
          car.paint.forEach((material) => {
            if (material.uniforms) {
              material.uniforms.uTime.value = seconds;
              material.uniforms.uScan.value = scan;
              material.uniforms.uBuild.value = Math.min(1, seconds / 2.2);
            }
          });
          updateLights(car, state, seconds, holoClock);
          holoClock = 0;
        } else if (!dirty && !animating) {
          return;
        }
        dirty = false;
        const distance = (state.speed / 3.6) * dt;
        const moving = state.speed > 2 && !state.orbit;

        roadOffset = (roadOffset + distance) % DASH_SPACING;
        dashes.forEach((dash) => {
          dash.position.x = dash.userData.baseX - roadOffset;
        });

        if (car) {
          car.angle += distance / car.radius;
          spin.setFromAxisAngle(AXES[car.type.spinAxis], car.angle * car.type.spinSign);
          car.wheels.forEach((wheel) => wheel.quaternion.copy(wheel.userData.rest).multiply(spin));

          const target = state.doorsOpen ? 1 : 0;
          if (car.door !== target) {
            // eased swing, roughly 1.5 s from closed to open
            car.door += Math.sign(target - car.door) * Math.min(Math.abs(target - car.door), dt / 1.5);
            const eased = car.door * car.door * (3 - 2 * car.door);
            spin.setFromAxisAngle(AXES.x, eased * DOOR_OPEN_RAD);
            car.doors.forEach((door) => door.quaternion.copy(door.userData.rest).multiply(spin));
          }
        }

        driveBlend += ((moving ? 1 : 0) - driveBlend) * Math.min(1, dt * 1.5);
        if (state.orbit && !pointers.size) {
          view.yaw += dt * 0.25 * (1 - driveBlend);
        }
        const flat = Math.cos(view.pitch) * view.dist;
        parkedPos.set(
          parkedTarget.x + Math.cos(view.yaw) * flat,
          parkedTarget.y + Math.sin(view.pitch) * view.dist,
          parkedTarget.z + Math.sin(view.yaw) * flat,
        );
        camera.position.lerpVectors(parkedPos, drivePos, driveBlend);
        camTarget.lerpVectors(parkedTarget, driveTarget, driveBlend);
        camera.lookAt(camTarget);

        renderer.render(scene, camera);
      },
    };
  };
})();

(function () {
  'use strict';

  const { state, $, toast } = window.core;
  const { t } = window.i18n;
  t.apply = window.i18n.apply;

  // Like in a Tesla, video, games and the browser are only available while standing still.
  const MAX_PARKED_SPEED = 5;
  const DOCK_KEY = 'dockApps';
  const DOCK_MAX = 6;
  const DOCK_DEFAULT = ['web:browser', 'web:notes'];
  const LONG_PRESS_MS = 550;

  const webApps = [];
  let current = null;

  /**
   * Web apps register themselves with {id, label, color, icon (SVG markup), parkedOnly, hidden, mount(el)}.
   * mount may return a cleanup function that runs when the window closes. Hidden apps are only opened
   * by code (the assistant's panels), they do not show up in the launcher or the dock.
   */
  window.WebApps = {
    register(app) {
      const existing = webApps.findIndex((a) => a.id === app.id);
      if (existing >= 0) {
        webApps.splice(existing, 1, app);
      } else {
        webApps.push(app);
      }
      renderDock();
    },
    unregister(id) {
      const index = webApps.findIndex((a) => a.id === id);
      if (index >= 0) {
        webApps.splice(index, 1);
      }
      if (current && current.app.id === id) {
        closeWindow();
      }
      renderDock();
    },
    close() {
      closeWindow();
    },
    current() {
      return current ? current.app : null;
    },
    has(id) {
      return webApps.some((a) => a.id === id && !a.hidden);
    },
    open(id) {
      const app = webApps.find((a) => a.id === id);
      if (app) {
        openWebApp(app);
      }
    },
  };

  function isMoving() {
    return state.driveLock && state.speed > MAX_PARKED_SPEED;
  }

  function openWebApp(app) {
    if (app.parkedOnly && isMoving()) {
      toast(t('Nur im Stand verfügbar'));
      return;
    }
    window.core.closeSheet();
    if (app.launch) {
      app.launch();
      return;
    }
    closeWindow();
    const body = $('app-body');
    $('app-title').textContent = t(app.label);
    $('app-window').hidden = false;
    current = { app, cleanup: app.mount(body) || null };
    t.apply(body);
  }

  function closeWindow() {
    if (current && current.cleanup) {
      current.cleanup();
    }
    current = null;
    $('app-window').hidden = true;
    $('app-body').innerHTML = '';
  }

  $('app-close').addEventListener('click', closeWindow);

  setInterval(() => {
    if (current && current.app.parkedOnly && isMoving()) {
      closeWindow();
      toast(t('App wegen Fahrt geschlossen'));
    }
  }, 1000);

  /**
   * Tap, long press and drag on one element, with mouse, touch or the knob (Enter is a tap).
   * A drag starts when the pointer moves after the long press, or right away when canDrag() says so
   * (the dock while it is in edit mode). Moving before the long press cancels it, that is scrolling.
   */
  const DRAG_THRESHOLD = 10;

  function gesture(el, { onTap, onLongPress, onDrag, canDrag }) {
    el.addEventListener('contextmenu', (e) => e.preventDefault());
    // keyboard and knob: click without pointer (detail 0)
    el.addEventListener('click', (e) => {
      if (e.detail === 0 && onTap) {
        onTap(e);
      }
    });
    el.addEventListener('pointerdown', (down) => {
      if (down.button > 0) {
        return;
      }
      let held = false;
      let done = false;
      const timer = setTimeout(() => {
        held = true;
        if (onLongPress) {
          onLongPress();
        }
      }, LONG_PRESS_MS);
      const finish = () => {
        done = true;
        clearTimeout(timer);
        document.removeEventListener('pointermove', move);
        document.removeEventListener('pointerup', up);
        document.removeEventListener('pointercancel', cancel);
      };
      const move = (e) => {
        if (done || Math.hypot(e.clientX - down.clientX, e.clientY - down.clientY) < DRAG_THRESHOLD) {
          return;
        }
        const drag = onDrag && (held || (canDrag && canDrag()));
        finish();
        if (drag) {
          onDrag(e);
        }
      };
      const up = (e) => {
        finish();
        if (!held && onTap) {
          onTap(e);
        }
      };
      const cancel = () => finish();
      document.addEventListener('pointermove', move);
      document.addEventListener('pointerup', up);
      document.addEventListener('pointercancel', cancel);
    });
  }

  function appTile(label, iconNode, locked, onClick, id) {
    const tile = document.createElement('button');
    tile.className = 'app-tile';
    tile.classList.toggle('locked', locked);
    tile.classList.toggle('pinned', dockIds.includes(id));
    tile.appendChild(iconNode);
    const name = document.createElement('span');
    name.textContent = label;
    tile.appendChild(name);
    // Hold, then drag it down into the dock (like the home screen of a phone).
    gesture(tile, {
      onTap: onClick,
      onLongPress: () => tile.classList.add('lifted'),
      onDrag: (e) => {
        tile.classList.remove('lifted');
        startDrag(id, tile, e, false);
      },
    });
    tile.addEventListener('pointerup', () => tile.classList.remove('lifted'));
    return tile;
  }

  // Dock shortcuts, stored as "web:<id>" or "pkg:<package>"

  let dockIds = readDock();

  function readDock() {
    try {
      const stored = JSON.parse(localStorage.getItem(DOCK_KEY));
      // shortcuts to installed apps ("pkg:") from older versions are dropped
      return Array.isArray(stored) ? stored.filter((id) => id.startsWith('web:')) : DOCK_DEFAULT.slice();
    } catch (e) {
      return DOCK_DEFAULT.slice();
    }
  }

  function saveDock() {
    try {
      localStorage.setItem(DOCK_KEY, JSON.stringify(dockIds));
    } catch (e) {
      // the dock still works for this session
    }
  }

  function resolve(id) {
    const app = webApps.find((a) => `web:${a.id}` === id && !a.hidden);
    return app && { label: app.label, locked: Boolean(app.parkedOnly), web: app, launch: () => openWebApp(app) };
  }

  function refreshLauncher() {
    const launcher = document.getElementById('launcher');
    if (launcher) {
      window.core.renderLauncher(launcher);
    }
  }

  function removeFromDock(id) {
    const entry = resolve(id);
    dockIds = dockIds.filter((d) => d !== id);
    saveDock();
    renderDock();
    refreshLauncher();
    toast(t('{0} aus dem Dock entfernt', t(entry ? entry.label : 'App')));
  }

  // Edit mode: icons wiggle, each has a remove badge, they can be dragged. The apps button stays.

  let editMode = false;

  function setEditMode(on) {
    editMode = on;
    $('dock').classList.toggle('dock-editing', on);
  }

  document.addEventListener(
    'pointerdown',
    (e) => {
      if (editMode && !dragging && !e.target.closest('.dock-app')) {
        setEditMode(false);
      }
    },
    true,
  );

  // Drag and drop into, inside and out of the dock

  let dragging = null;

  function startDrag(id, source, e, fromDock) {
    const icon = source.querySelector('.dock-app-icon, .app-icon');
    const rect = icon.getBoundingClientRect();
    const ghost = icon.cloneNode(true);
    ghost.classList.add('drag-ghost');
    Object.assign(ghost.style, { width: `${rect.width}px`, height: `${rect.height}px` });
    document.body.appendChild(ghost);
    source.classList.add('drag-source');
    document.body.classList.add('dragging-app');
    dragging = { id, ghost, source, fromDock, dx: e.clientX - rect.left, dy: e.clientY - rect.top, index: null };
    document.addEventListener('pointermove', dragMove);
    document.addEventListener('pointerup', dragEnd);
    document.addEventListener('pointercancel', dragEnd);
    dragMove(e);
  }

  function dockItems() {
    return [...$('dock-apps').querySelectorAll('.dock-app:not(.drag-source)')];
  }

  /** Where the icon would land in the dock, null when the pointer is not over the dock. */
  function dropIndex(x, y) {
    const dock = $('dock').getBoundingClientRect();
    if (y < dock.top - dock.height * 0.3) {
      return null;
    }
    const items = dockItems();
    const index = items.findIndex((el) => {
      const r = el.getBoundingClientRect();
      return x < r.left + r.width / 2;
    });
    return index < 0 ? items.length : index;
  }

  function dragMove(e) {
    const d = dragging;
    d.ghost.style.transform = `translate(${e.clientX - d.dx}px, ${e.clientY - d.dy}px) scale(1.15)`;
    const index = dropIndex(e.clientX, e.clientY);
    if (index === d.index) {
      return;
    }
    d.index = index;
    $('dock-apps').querySelectorAll('.dock-gap').forEach((g) => g.remove());
    $('dock-tray').classList.toggle('drop-target', index !== null);
    if (index !== null) {
      const gap = document.createElement('div');
      gap.className = 'dock-gap';
      const items = dockItems();
      $('dock-apps').insertBefore(gap, items[index] || null);
    }
  }

  function dragEnd() {
    const d = dragging;
    dragging = null;
    document.removeEventListener('pointermove', dragMove);
    document.removeEventListener('pointerup', dragEnd);
    document.removeEventListener('pointercancel', dragEnd);
    d.ghost.remove();
    d.source.classList.remove('drag-source');
    document.body.classList.remove('dragging-app');
    $('dock-tray').classList.remove('drop-target');

    if (d.index === null) {
      // dragged out of the dock: gone, like on a Mac
      if (d.fromDock) {
        removeFromDock(d.id);
      } else {
        renderDock();
      }
      return;
    }
    const shown = dockItems().map((el) => el.dataset.id);
    const isNew = !dockIds.includes(d.id);
    if (isNew && shown.length >= DOCK_MAX) {
      toast(t('Dock ist voll, höchstens {0} Apps', DOCK_MAX));
      renderDock();
      return;
    }
    shown.splice(d.index, 0, d.id);
    // shortcuts to apps that are not installed right now keep their place at the end
    dockIds = shown.concat(dockIds.filter((id) => !shown.includes(id)));
    saveDock();
    renderDock();
    refreshLauncher();
    if (isNew) {
      const entry = resolve(d.id);
      toast(t('{0} zum Dock hinzugefügt', t(entry ? entry.label : 'App')));
    }
  }

  let dockMoving = null;

  function renderDock() {
    const dock = $('dock-apps');
    dockMoving = isMoving();
    dock.innerHTML = '';
    dockIds.forEach((id) => {
      const entry = resolve(id);
      if (!entry) {
        return;
      }
      const icon = document.createElement('div');
      icon.style.background = entry.web.color;
      icon.innerHTML = entry.web.icon;
      icon.className = 'dock-app-icon';
      const btn = document.createElement('button');
      btn.className = 'dock-app';
      btn.dataset.id = id;
      btn.setAttribute('aria-label', t(entry.label));
      btn.classList.toggle('locked', entry.locked && dockMoving);
      const caption = document.createElement('span');
      caption.className = 'dock-label';
      caption.textContent = t(entry.label);
      const remove = document.createElement('span');
      remove.className = 'dock-remove';
      remove.textContent = '−';
      remove.setAttribute('aria-label', t('Entfernen'));
      remove.addEventListener('pointerdown', (e) => e.stopPropagation());
      remove.addEventListener('click', (e) => {
        e.stopPropagation();
        removeFromDock(id);
      });
      btn.append(icon, caption, remove);
      gesture(btn, {
        onTap: () => {
          if (!editMode) {
            entry.launch();
          }
        },
        onLongPress: () => setEditMode(true),
        onDrag: (e) => startDrag(id, btn, e, true),
        canDrag: () => editMode,
      });
      dock.appendChild(btn);
    });
  }

  // web apps register after this file, so the dock is built once everything has loaded
  window.addEventListener('load', renderDock);
  setInterval(() => {
    if (dockMoving !== isMoving()) {
      renderDock();
    }
  }, 1000);

  window.core.renderLauncher = function (container) {
    container.innerHTML = '';
    const moving = isMoving();

    const ownTitle = document.createElement('h2');
    ownTitle.textContent = t('Apps');
    const ownGrid = document.createElement('div');
    ownGrid.className = 'app-grid';
    webApps.filter((app) => !app.hidden).forEach((app) => {
      const icon = document.createElement('div');
      icon.className = 'app-icon';
      icon.style.background = app.color;
      icon.innerHTML = app.icon;
      ownGrid.appendChild(appTile(t(app.label), icon, Boolean(app.parkedOnly) && moving, () => openWebApp(app), `web:${app.id}`));
    });

    const hint = document.createElement('p');
    hint.className = 'credits';
    hint.textContent = t('Halte eine App gedrückt und zieh sie nach unten ins Dock.');
    container.append(hint, ownTitle, ownGrid);
  };
})();

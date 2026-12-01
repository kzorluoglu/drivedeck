/* global qrcode */
// App Store and runtime for installed apps.
//
// The catalog (index.json, built from GitHub repos with the topic "drivedeck-app") comes from the
// host. Installed apps run in an iframe under their own origin ddapp://<id>/ and talk to the shell
// through the SDK (host/src/sdk.js) with postMessage. This file checks their permissions.
(function () {
  'use strict';

  const { state, device, toast } = window.core;
  const { t } = window.i18n;
  const host = window.DriveDeck || null;

  const PERMISSIONS = {
    vehicle: 'Fahrzeugdaten (Tempo)',
    location: 'Standort',
    speech: 'Sprachausgabe',
  };
  const ICON_STORE =
    '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M4 7h16l-1.5 12h-13z"/><path d="M9 10V6a3 3 0 0 1 6 0v4"/></svg>';

  let installed = [];
  let catalog = null;
  let openFrame = null;

  // Installed apps

  function appId(manifest) {
    return `ext.${manifest.id}`;
  }

  function registerInstalled(manifest) {
    // The icon ends up in innerHTML, so the path from the manifest is URL-encoded.
    const src = manifest.icon ? `ddapp://${manifest.id}/${encodeURI(manifest.icon).replace(/["'<>]/g, '')}` : null;
    window.WebApps.register({
      id: appId(manifest),
      label: manifest.name,
      color: manifest.color || '#3a3d44',
      icon: src ? `<img class="ext-icon" src="${src}" alt="">` : ICON_STORE,
      parkedOnly: Boolean(manifest.parkedOnly),
      manifest,
      mount(el) {
        const frame = document.createElement('iframe');
        frame.className = 'ext-frame';
        frame.src = `ddapp://${manifest.id}/${manifest.entry || 'index.html'}`;
        // Own origin, no access to the shell. Popups and top navigation stay blocked.
        frame.setAttribute('sandbox', 'allow-scripts allow-same-origin allow-forms');
        frame.setAttribute('allow', 'autoplay');
        el.appendChild(frame);
        openFrame = { frame, manifest };
        return () => {
          openFrame = null;
        };
      },
    });
  }

  async function loadInstalled() {
    if (!host) {
      return;
    }
    try {
      const list = await host.installedApps();
      installed.forEach((m) => {
        if (!list.some((n) => n.id === m.id)) {
          window.WebApps.unregister(appId(m));
        }
      });
      installed = list;
      installed.forEach(registerInstalled);
    } catch (e) {
      console.error(`installed apps: ${e.message}`);
    }
  }

  // Calls from apps (SDK)

  const handlers = {
    toast: (m, args) => toast(String(args.text).slice(0, 200)),
    speak: (m, args) => {
      need(m, 'speech');
      if (device && device.speak) {
        device.speak(String(args.text).slice(0, 500));
      }
    },
    vehicle: (m) => {
      need(m, 'vehicle');
      return { speed: Math.round(state.speed || 0), moving: (state.speed || 0) > 5 };
    },
    location: (m) => {
      need(m, 'location');
      const marker = window.core.carMarker;
      if (!marker) {
        return null;
      }
      const p = marker.getLatLng();
      return { lat: p.lat, lng: p.lng };
    },
    language: () => (typeof window.i18n.lang === 'function' ? window.i18n.lang() : window.i18n.lang),
    close: () => window.WebApps.close(),
  };

  function need(manifest, permission) {
    if (!(manifest.permissions || []).includes(permission)) {
      throw new Error(`permission "${permission}" missing in drivedeck.json`);
    }
  }

  window.addEventListener('message', async (event) => {
    const msg = event.data;
    if (!openFrame || event.source !== openFrame.frame.contentWindow || !msg || msg.drivedeck !== 'call') {
      return;
    }
    const reply = (ok, value, error) =>
      event.source.postMessage({ drivedeck: 'reply', id: msg.id, ok, value, error }, '*');
    const handler = handlers[msg.method];
    if (!handler) {
      reply(false, null, `unknown method ${msg.method}`);
      return;
    }
    try {
      reply(true, await handler(openFrame.manifest, msg.args || {}));
    } catch (e) {
      reply(false, null, e.message);
    }
  });

  // Store

  function el(tag, className, text) {
    const node = document.createElement(tag);
    if (className) {
      node.className = className;
    }
    if (text !== undefined) {
      node.textContent = text;
    }
    return node;
  }

  function stateOf(entry) {
    const local = installed.find((m) => m.id === entry.id);
    if (!local) {
      return 'missing';
    }
    return local.version === entry.version ? 'current' : 'outdated';
  }

  // Catalog icons are URLs, icons of installed apps are paths inside the app.
  function iconUrl(entry) {
    if (!entry.icon) {
      return null;
    }
    return /^(https:|data:)/.test(entry.icon) ? entry.icon : `ddapp://${entry.id}/${entry.icon}`;
  }

  function iconNode(entry) {
    const icon = el('div', 'app-icon');
    icon.style.background = entry.color || '#3a3d44';
    const url = iconUrl(entry);
    if (url) {
      const img = el('img', 'ext-icon');
      img.src = url;
      img.alt = '';
      icon.appendChild(img);
    } else {
      icon.innerHTML = ICON_STORE;
    }
    return icon;
  }

  function qr(text) {
    const code = qrcode(0, 'M');
    code.addData(text);
    code.make();
    const img = el('img', 'store-qr');
    img.src = code.createDataURL(5, 2);
    return img;
  }

  function mountStore(body) {
    const root = el('div', 'store');
    const tabs = el('div', 'store-tabs');
    const content = el('div', 'store-content');
    root.append(tabs, content);
    body.appendChild(root);
    let tab = 'discover';
    let alive = true;

    function renderTabs() {
      tabs.innerHTML = '';
      [
        ['discover', t('Entdecken')],
        ['installed', t('Installiert')],
      ].forEach(([key, label]) => {
        const button = el('button', `store-tab${tab === key ? ' active' : ''}`, label);
        button.addEventListener('click', () => {
          tab = key;
          render();
        });
        tabs.appendChild(button);
      });
    }

    function render() {
      if (!alive) {
        return;
      }
      renderTabs();
      content.innerHTML = '';
      if (!host) {
        content.appendChild(el('p', 'store-empty', t('Der App Store braucht den DriveDeck-Host.')));
        return;
      }
      if (tab === 'installed') {
        renderList(installed.map((m) => ({ ...findInCatalog(m.id), ...m, local: true })));
        return;
      }
      if (!catalog) {
        content.appendChild(el('p', 'store-empty', t('Katalog wird geladen ...')));
        return;
      }
      if (catalog.error) {
        content.appendChild(el('p', 'store-empty', t('Katalog nicht erreichbar: {0}', catalog.error)));
        return;
      }
      renderList(catalog.apps || []);
    }

    function findInCatalog(id) {
      return (catalog && !catalog.error && (catalog.apps || []).find((a) => a.id === id)) || {};
    }

    function renderList(entries) {
      if (!entries.length) {
        content.appendChild(el('p', 'store-empty', tab === 'installed' ? t('Noch keine Apps installiert.') : t('Noch keine Apps im Katalog.')));
        return;
      }
      const grid = el('div', 'store-grid');
      entries.forEach((entry) => {
        const card = el('button', 'store-card');
        const text = el('div', 'store-card-text');
        text.append(el('b', '', entry.name), el('small', '', entry.author ? `${entry.author} · ★ ${entry.stars || 0}` : `v${entry.version}`));
        text.appendChild(el('p', '', entry.description || ''));
        card.append(iconNode(entry), text);
        card.addEventListener('click', () => renderDetail(entry));
        grid.appendChild(card);
      });
      content.appendChild(grid);
    }

    function renderDetail(entry) {
      content.innerHTML = '';
      const detail = el('div', 'store-detail');
      const main = el('div', 'store-detail-main');
      const side = el('div', 'store-detail-side');
      detail.append(main, side);
      content.appendChild(detail);

      const back = el('button', 'store-back', `‹ ${t('Zurück')}`);
      back.addEventListener('click', render);
      const head = el('div', 'store-head');
      const title = el('div');
      title.append(el('h2', '', entry.name), el('small', '', [entry.author, entry.version && `v${entry.version}`, entry.stars !== undefined && `★ ${entry.stars}`].filter(Boolean).join(' · ')));
      head.append(iconNode(entry), title);
      main.append(back, head, el('p', 'store-desc', entry.description || ''));

      const perms = (entry.permissions || []).filter((p) => PERMISSIONS[p]);
      main.appendChild(el('h3', '', t('Berechtigungen')));
      main.appendChild(el('p', 'store-perms', perms.length ? perms.map((p) => t(PERMISSIONS[p])).join(', ') : t('Keine')));

      const actions = el('div', 'store-actions');
      main.appendChild(actions);
      renderActions(entry, actions);

      if (entry.repo) {
        main.appendChild(el('h3', '', t('Bewertungen')));
        const reviews = el('div', 'store-reviews', t('Wird geladen ...'));
        main.appendChild(reviews);
        loadReviews(entry.repo, reviews);

        const url = `https://github.com/${entry.repo}`;
        const star = el('div', 'store-qr-box');
        star.append(qr(url), el('span', '', t('Mit dem Handy scannen: Stern vergeben')));
        const review = el('div', 'store-qr-box');
        review.append(qr(`${url}/issues/new?title=${encodeURIComponent('[review] ')}`), el('span', '', t('Mit dem Handy scannen: Bewertung schreiben')));
        side.append(star, review);
      }
    }

    function renderActions(entry, actions) {
      actions.innerHTML = '';
      const status = stateOf(entry);
      const button = (label, cls, onClick) => {
        const b = el('button', `store-btn ${cls}`, label);
        b.addEventListener('click', onClick);
        actions.appendChild(b);
        return b;
      };
      if (status !== 'current' && entry.download) {
        const b = button(status === 'outdated' ? t('Aktualisieren') : t('Installieren'), 'primary', async () => {
          b.disabled = true;
          b.textContent = t('Wird installiert ...');
          try {
            await host.installApp(entry);
            await loadInstalled();
            toast(t('{0} installiert', entry.name));
          } catch (e) {
            toast(t('Installation fehlgeschlagen: {0}', e.message));
          }
          renderActions(entry, actions);
        });
      }
      if (status !== 'missing') {
        button(t('Öffnen'), status === 'current' ? 'primary' : '', () => window.WebApps.open(`ext.${entry.id}`));
        button(t('Entfernen'), 'danger', async () => {
          try {
            await host.removeApp(entry.id);
            await loadInstalled();
            toast(t('{0} entfernt', entry.name));
          } catch (e) {
            toast(e.message);
          }
          renderActions(entry, actions);
        });
      }
    }

    async function loadReviews(repo, box) {
      try {
        const response = await fetch(`https://api.github.com/repos/${repo}/issues?state=all&per_page=50`);
        if (!response.ok) {
          throw new Error(`GitHub ${response.status}`);
        }
        const issues = (await response.json()).filter((i) => !i.pull_request && /^\[review\]/i.test(i.title));
        box.innerHTML = '';
        if (!issues.length) {
          box.textContent = t('Noch keine Bewertungen.');
          return;
        }
        issues.slice(0, 10).forEach((issue) => {
          const item = el('div', 'store-review');
          const titleText = issue.title.replace(/^\[review\]\s*/i, '');
          item.append(
            el('b', '', `${issue.user.login} · ${new Date(issue.created_at).toLocaleDateString()}`),
            el('p', '', [titleText, (issue.body || '').slice(0, 300)].filter(Boolean).join('\n')),
          );
          box.appendChild(item);
        });
      } catch (e) {
        box.textContent = t('Bewertungen nicht erreichbar: {0}', e.message);
      }
    }

    render();
    if (host) {
      host
        .catalog()
        .then((data) => {
          catalog = data;
        })
        .catch((e) => {
          catalog = { error: e.message };
        })
        .then(render);
    }
    return () => {
      alive = false;
    };
  }

  window.WebApps.register({
    id: 'store',
    label: 'App Store',
    color: '#2f6fed',
    icon: ICON_STORE,
    mount: mountStore,
  });

  window.addEventListener('load', loadInstalled);
})();

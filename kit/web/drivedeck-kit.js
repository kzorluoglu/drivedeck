// DriveDeck Kit for web apps, served to every app as /drivedeck-kit.js (together with
// /drivedeck-kit.css). Components:
//
//   <dd-app title="Weather">            header with title and back button, holds the pages
//     <dd-page id="home">               one screen; DriveDeckKit.push('details') opens another
//       <dd-list title="Today">         grouped rows
//         <dd-row title="Berlin" subtitle="Sunny" detail="21°" to="details"></dd-row>
//       </dd-list>
//       <dd-toggle title="Alerts" checked></dd-toggle>
//       <dd-slider title="Volume" min="0" max="100" value="40"></dd-slider>
//       <dd-tabs><button value="day" aria-selected="true">Day</button><button value="week">Week</button></dd-tabs>
//       <dd-empty title="No data" text="Try again later"></dd-empty>
//       <button class="dd-button primary">OK</button>
//     </dd-page>
//   </dd-app>
//
// The kit takes colors, sizes and the driving rules from the car (kit/layout.json), moves the focus
// with the arrow keys (the rotary knob sends them) and goes back with Escape.
(() => {
  const root = document.documentElement;
  const stack = [];
  let app = null;

  // Tokens and rules of the car

  const cssVars = {
    'color.background': '--dd-background',
    'color.surface': '--dd-surface',
    'color.surfaceRaised': '--dd-surface-raised',
    'color.text': '--dd-text',
    'color.textMuted': '--dd-text-muted',
    'color.accent': '--dd-accent',
    'color.danger': '--dd-danger',
    'color.success': '--dd-success',
    'color.focus': '--dd-focus',
    'font.family': '--dd-font',
    'font.title': '--dd-font-title',
    'font.body': '--dd-font-body',
    'font.caption': '--dd-font-caption',
    'space.xs': '--dd-space-xs',
    'space.s': '--dd-space-s',
    'space.m': '--dd-space-m',
    'space.l': '--dd-space-l',
    'space.xl': '--dd-space-xl',
    'radius.s': '--dd-radius-s',
    'radius.m': '--dd-radius-m',
    controlHeight: '--dd-control-height',
  };

  function applyLayout(layout) {
    const tokens = layout.tokens || {};
    Object.entries(cssVars).forEach(([path, name]) => {
      const value = path.split('.').reduce((o, k) => (o ? o[k] : undefined), tokens);
      if (value !== undefined) {
        root.style.setProperty(name, typeof value === 'number' ? `${value}px` : value);
      }
    });
    const rules = layout.rules || {};
    if (rules.minTouchTarget) {
      root.style.setProperty('--dd-min-touch', `${rules.minTouchTarget}px`);
    }
    const driving = rules.whileDriving || {};
    const style = document.createElement('style');
    style.textContent = driving.maxListItems
      ? `html.dd-driving dd-list > dd-row:nth-of-type(n+${driving.maxListItems + 1}),
         html.dd-driving dd-list > dd-toggle:nth-of-type(n+${driving.maxListItems + 1}) { display: none; }`
      : '';
    document.head.appendChild(style);
    root.classList.toggle('dd-no-input', driving.textInput === false);
  }

  fetch('/drivedeck-layout.json')
    .then((r) => (r.ok ? r.json() : null))
    .then((layout) => layout && applyLayout(layout))
    .catch(() => {});

  // While the car drives, [dd-parked-only] disappears, long lists get short, text input is locked.
  async function pollDriving() {
    if (!window.drivedeck || !window.drivedeck.driving) {
      return;
    }
    try {
      const { moving } = await window.drivedeck.driving();
      if (root.classList.contains('dd-driving') !== moving) {
        root.classList.toggle('dd-driving', moving);
        document.dispatchEvent(new CustomEvent('dd-driving', { detail: { moving } }));
      }
    } catch (e) {
      // outside DriveDeck (plain browser) there is no car
    }
  }
  setInterval(pollDriving, 1000);
  pollDriving();

  // Helpers

  function el(tag, className, text) {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined && text !== null) node.textContent = text;
    return node;
  }

  function makeActivatable(node) {
    node.tabIndex = 0;
    node.setAttribute('role', 'button');
    node.addEventListener('keydown', (e) => {
      if (e.key === 'Enter' || e.key === ' ') {
        e.preventDefault();
        node.click();
      }
    });
  }

  function rowText(node) {
    const text = el('div', 'dd-row-text', node.getAttribute('title'));
    if (node.hasAttribute('subtitle')) {
      text.appendChild(el('small', '', node.getAttribute('subtitle')));
    }
    return text;
  }

  // Components

  class DdApp extends HTMLElement {
    connectedCallback() {
      // The kit is loaded in <head>, so <dd-app> is upgraded before its pages are parsed.
      if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', () => this.init(), { once: true });
      } else {
        this.init();
      }
    }

    init() {
      if (this.header) return;
      app = this;
      this.header = el('div', 'dd-header');
      this.back = el('button', 'dd-back', '‹');
      this.back.setAttribute('aria-label', 'Back');
      this.back.addEventListener('click', () => DriveDeckKit.pop());
      this.titleNode = el('h1');
      this.header.append(this.back, this.titleNode);
      this.querySelectorAll(':scope > [slot="actions"]').forEach((a) => this.header.appendChild(a));
      this.prepend(this.header);
      const first = this.querySelector(':scope > dd-page');
      if (first) {
        stack.length = 0;
        stack.push(first.id);
      }
      render();
    }
  }

  class DdPage extends HTMLElement {}

  class DdList extends HTMLElement {}

  class DdRow extends HTMLElement {
    connectedCallback() {
      if (this.built) return;
      this.built = true;
      this.classList.add('dd-row');
      if (this.hasAttribute('icon')) {
        this.appendChild(el('span', 'dd-row-icon', this.getAttribute('icon')));
      }
      this.appendChild(rowText(this));
      if (this.hasAttribute('detail')) {
        this.appendChild(el('span', 'dd-row-detail', this.getAttribute('detail')));
      }
      const target = this.getAttribute('to');
      if (target || this.hasAttribute('chevron')) {
        this.appendChild(el('span', 'dd-row-chevron'));
      }
      if (target || this.hasAttribute('chevron') || this.onclick || this.hasAttribute('action')) {
        makeActivatable(this);
      }
      if (target) {
        this.addEventListener('click', () => DriveDeckKit.push(target));
      }
    }
  }

  class DdToggle extends HTMLElement {
    connectedCallback() {
      if (this.input) return;
      this.classList.add('dd-row');
      this.input = el('input', 'dd-switch');
      this.input.type = 'checkbox';
      this.input.checked = this.hasAttribute('checked');
      this.input.setAttribute('aria-label', this.getAttribute('title') || '');
      this.input.addEventListener('change', () => {
        this.toggleAttribute('checked', this.input.checked);
        this.dispatchEvent(new CustomEvent('change', { detail: { checked: this.input.checked } }));
      });
      this.append(rowText(this), this.input);
      this.addEventListener('click', (e) => {
        if (e.target !== this.input) this.input.click();
      });
    }

    get checked() {
      return this.input ? this.input.checked : this.hasAttribute('checked');
    }

    set checked(value) {
      this.toggleAttribute('checked', Boolean(value));
      if (this.input) this.input.checked = Boolean(value);
    }
  }

  class DdSlider extends HTMLElement {
    connectedCallback() {
      if (this.input) return;
      this.classList.add('dd-row');
      this.input = el('input', 'dd-range');
      this.input.type = 'range';
      ['min', 'max', 'step', 'value'].forEach((a) => {
        if (this.hasAttribute(a)) this.input.setAttribute(a, this.getAttribute(a));
      });
      this.input.setAttribute('aria-label', this.getAttribute('title') || '');
      this.append(rowText(this), this.input);
    }

    get value() {
      return this.input ? Number(this.input.value) : Number(this.getAttribute('value'));
    }
  }

  class DdTabs extends HTMLElement {
    connectedCallback() {
      if (this.built) return;
      this.built = true;
      this.setAttribute('role', 'tablist');
      this.addEventListener('click', (e) => {
        const button = e.target.closest('button');
        if (!button || button.parentElement !== this) return;
        this.querySelectorAll(':scope > button').forEach((b) => b.setAttribute('aria-selected', String(b === button)));
        this.dispatchEvent(new CustomEvent('change', { detail: { value: button.value } }));
      });
    }

    get value() {
      const selected = this.querySelector(':scope > button[aria-selected="true"]');
      return selected ? selected.value : null;
    }
  }

  class DdEmpty extends HTMLElement {
    connectedCallback() {
      if (this.built) return;
      this.built = true;
      if (this.hasAttribute('icon')) this.appendChild(el('div', '', this.getAttribute('icon')));
      if (this.hasAttribute('title')) this.appendChild(el('b', '', this.getAttribute('title')));
      if (this.hasAttribute('text')) this.appendChild(el('span', '', this.getAttribute('text')));
    }
  }

  customElements.define('dd-app', DdApp);
  customElements.define('dd-page', DdPage);
  customElements.define('dd-list', DdList);
  customElements.define('dd-row', DdRow);
  customElements.define('dd-toggle', DdToggle);
  customElements.define('dd-slider', DdSlider);
  customElements.define('dd-tabs', DdTabs);
  customElements.define('dd-empty', DdEmpty);

  // Navigation stack

  function render() {
    if (!app) return;
    const top = stack[stack.length - 1];
    let title = app.getAttribute('title') || document.title;
    app.querySelectorAll(':scope > dd-page').forEach((page) => {
      const active = page.id === top;
      page.toggleAttribute('active', active);
      if (active && page.hasAttribute('title') && stack.length > 1) title = page.getAttribute('title');
    });
    app.titleNode.textContent = title;
    app.back.hidden = stack.length < 2;
  }

  function focusables() {
    const page = app && app.querySelector(':scope > dd-page[active]');
    const scope = [app && app.header, page || document.body].filter(Boolean);
    return scope
      .flatMap((s) => [...s.querySelectorAll('button, [tabindex="0"], input, select, textarea, a[href]')])
      .filter((n) => !n.disabled && !n.hidden && n.offsetParent !== null);
  }

  // The knob turns into arrow keys, a press into Enter, the back button into Escape.
  document.addEventListener('keydown', (e) => {
    if (e.target.matches && e.target.matches('input[type="text"], textarea')) return;
    const step = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[e.key];
    if (step) {
      if (e.target.matches && e.target.matches('input[type="range"]') && (e.key === 'ArrowLeft' || e.key === 'ArrowRight')) return;
      const list = focusables();
      if (!list.length) return;
      e.preventDefault();
      const index = list.indexOf(document.activeElement);
      const next = list[(index + step + list.length) % list.length] || list[0];
      next.focus();
      next.scrollIntoView({ block: 'nearest' });
    } else if (e.key === 'Escape' && stack.length > 1) {
      e.preventDefault();
      DriveDeckKit.pop();
    }
  });

  window.DriveDeckKit = {
    /** Opens the page with this id on top of the current one. */
    push(id) {
      if (!app || !app.querySelector(`:scope > dd-page#${CSS.escape(id)}`)) return;
      stack.push(id);
      render();
      const first = focusables()[1];
      if (first) first.focus();
    },
    /** Back to the previous page. */
    pop() {
      if (stack.length > 1) {
        stack.pop();
        render();
      }
    },
    /** True while the car drives (updated every second). */
    get driving() {
      return root.classList.contains('dd-driving');
    },
  };
})();

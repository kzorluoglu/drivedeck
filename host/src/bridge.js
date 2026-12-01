// Injected into the UI before any page script runs. Provides window.TBox, the same object the
// Android version exposed, so the UI code works unchanged. Getters answer from a local cache that
// the host keeps up to date through window.__drivedeck.setState(); everything else is sent to the
// host as a JSON message.
(() => {
  const state = { version: '__VERSION__', volume: 0, maxVolume: 100 };
  const send = (cmd, args = {}) => window.ipc.postMessage(JSON.stringify({ cmd, ...args }));

  // Calls that answer later: the host calls window.__drivedeck.resolve(id, ok, value).
  const pending = new Map();
  let nextId = 1;
  const request = (cmd, args = {}) =>
    new Promise((resolve, reject) => {
      const callId = nextId++;
      pending.set(callId, { resolve, reject });
      send(cmd, { ...args, callId });
    });

  window.__drivedeck = {
    setState(patch) {
      Object.assign(state, patch);
    },
    resolve(callId, ok, value) {
      const call = pending.get(callId);
      if (!call) {
        return;
      }
      pending.delete(callId);
      if (ok) {
        call.resolve(value);
      } else {
        call.reject(new Error(value));
      }
    },
  };

  // System services of the new Linux host, used by the store and the app runtime.
  // Called when the phone saved settings, the UI replaces it to react.
  window.__drivedeck.settingsChanged = () => {};

  // Set by store.js: events of the compositor and SDK calls of native apps.
  window.__drivedeck.compositorEvent = () => {};
  window.__drivedeck.nativeCall = (appId, callId) =>
    send('nativeReply', { callId, ok: false, value: 'shell not ready' });

  window.DriveDeck = {
    /** "linux-aarch64", "macos-aarch64", ... picks the download of native apps in the catalog. */
    platform: '__PLATFORM__',
    /** True when the shell runs in the DriveDeck compositor and native apps get the app area. */
    compositor: __COMPOSITOR__,
    /** Programs that come with the system, e.g. "system.browser" when Chromium is installed. */
    systemApps: __SYSTEM_APPS__,
    catalog: () => request('catalog'),
    installedApps: () => request('installedApps'),
    installApp: (entry) => {
      const download =
        entry.type === 'native'
          ? (entry.downloads || {})[window.DriveDeck.platform]
          : { url: entry.download, sha256: entry.sha256 };
      if (!download || !download.url) {
        return Promise.reject(new Error(entry.type === 'native' ? `no build for ${window.DriveDeck.platform}` : 'no download'));
      }
      return request('installApp', { id: entry.id, url: download.url, sha256: download.sha256 || null });
    },
    removeApp: (id) => request('removeApp', { id }),
    /** Setup from the phone: {url, seconds} for the QR code. */
    setupStart: () => request('setupStart'),
    setupStop: () => send('setupStop'),
    /** Settings without secrets ({openrouterKey: true, ...}). */
    settings: () => request('settings'),
    /** rect in screen pixels, where the native app is shown. */
    nativeOpen: (id, rect) => request('nativeOpen', { id, rect }),
    nativeHide: () => send('nativeHide'),
    nativeClose: (id) => send('nativeClose', { id }),
    nativeReply: (callId, ok, value) => send('nativeReply', { callId, ok, value: value === undefined ? null : value }),
  };

  // Page errors end up in the terminal of the host, there is no other console on the car.
  window.addEventListener('error', (e) => {
    send('log', { level: 'error', msg: `${e.message} (${e.filename}:${e.lineno})` });
  });
  window.addEventListener('unhandledrejection', (e) => {
    const reason = e.reason && e.reason.stack ? e.reason.stack : String(e.reason);
    send('log', { level: 'error', msg: `unhandled rejection: ${reason}` });
  });
  const consoleError = console.error.bind(console);
  console.error = (...args) => {
    send('log', { level: 'error', msg: args.map(String).join(' ') });
    consoleError(...args);
  };

  window.TBox = {
    appVersion: () => state.version,
    getVolume: () => state.volume,
    getMaxVolume: () => state.maxVolume,
    setVolume(value) {
      state.volume = value;
      send('setVolume', { value });
    },
    speak: (text) => send('speak', { text: String(text) }),
    setSpeechLanguage: (tag) => send('setSpeechLanguage', { tag: String(tag) }),
    // The assistant (apps/assistant.js, browser.js): language model and speech recognition through
    // OpenRouter, the browser through DevTools. Answers arrive at window.core.native(id, payload).
    getAssistantState: () => JSON.stringify(state.assistant || { hasKey: false, model: '', logins: [] }),
    llm: (id, request) => send('device', { id, op: 'llm', arg: String(request) }),
    listen: (id, tag) => send('device', { id, op: 'listen', arg: String(tag) }),
    stopListening: () => send('device', { id: 0, op: 'stopListen', arg: '' }),
    // There are no Android system screens anymore, the UI shows its own fallback.
    openSystem: () => false,
  };

  // The browser of the assistant is Chromium (a native window), only where it is installed.
  if (__SYSTEM_APPS__.includes('system.browser')) {
    Object.assign(window.TBox, {
      browserEval: (id, expression) => send('device', { id, op: 'eval', arg: String(expression) }),
      browserFillLogin: (id) => send('device', { id, op: 'fillLogin', arg: '' }),
      browserLoad: (url) => send('device', { id: 0, op: 'load', arg: String(url) }),
      browserBack: () => send('device', { id: 0, op: 'back', arg: '' }),
      // the compositor places the window, nothing to do here
      browserShow() {},
      browserHide() {},
    });
  }
})();

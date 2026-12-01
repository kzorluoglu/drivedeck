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
  window.DriveDeck = {
    catalog: () => request('catalog'),
    installedApps: () => request('installedApps'),
    installApp: (entry) => request('installApp', { id: entry.id, url: entry.download, sha256: entry.sha256 || null }),
    removeApp: (id) => request('removeApp', { id }),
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
    stopListening() {},
    // There are no Android system screens anymore, the UI shows its own fallback.
    openSystem: () => false,
  };
})();

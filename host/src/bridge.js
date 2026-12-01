// Injected into the UI before any page script runs. Provides window.TBox, the same object the
// Android version exposed, so the UI code works unchanged. Getters answer from a local cache that
// the host keeps up to date through window.__drivedeck.setState(); everything else is sent to the
// host as a JSON message.
(() => {
  const state = { version: '__VERSION__', volume: 0, maxVolume: 100 };
  const send = (cmd, args = {}) => window.ipc.postMessage(JSON.stringify({ cmd, ...args }));

  window.__drivedeck = {
    setState(patch) {
      Object.assign(state, patch);
    },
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

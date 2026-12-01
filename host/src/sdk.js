// DriveDeck app SDK, served to every app as /drivedeck-sdk.js:
//
//   <script src="/drivedeck-sdk.js"></script>
//   const car = await drivedeck.vehicle();   // needs "vehicle" in the manifest permissions
//
// The app runs in its own frame and origin. Calls go to the DriveDeck shell with postMessage, the
// shell checks the permissions from drivedeck.json and answers.
(() => {
  const pending = new Map();
  let nextId = 1;

  window.addEventListener('message', (event) => {
    if (event.source !== window.parent || !event.data || event.data.drivedeck !== 'reply') {
      return;
    }
    const call = pending.get(event.data.id);
    if (!call) {
      return;
    }
    pending.delete(event.data.id);
    if (event.data.ok) {
      call.resolve(event.data.value);
    } else {
      call.reject(new Error(event.data.error));
    }
  });

  function call(method, args = {}) {
    return new Promise((resolve, reject) => {
      const id = nextId++;
      pending.set(id, { resolve, reject });
      window.parent.postMessage({ drivedeck: 'call', id, method, args }, '*');
    });
  }

  window.drivedeck = {
    /** Short message at the bottom of the screen. */
    toast: (text) => call('toast', { text: String(text) }),
    /** Reads the text aloud. Permission "speech". */
    speak: (text) => call('speak', { text: String(text) }),
    /** {speed, moving}, speed in km/h. Permission "vehicle". */
    vehicle: () => call('vehicle'),
    /** {lat, lng} or null without a GPS fix. Permission "location". */
    location: () => call('location'),
    /** {moving}: true while the car drives. No permission, the kit uses it for the driving rules. */
    driving: () => call('driving'),
    /** Language of the interface: "de", "tr" or "en". */
    language: () => call('language'),
    /** Closes the app window. */
    close: () => call('close'),
  };
})();

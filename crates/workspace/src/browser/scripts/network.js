// Records fetch and XHR calls (browser_network) and counts the ones still running (network idle wait).
(function () {
  if (!window.__mirai || window.top !== window || window.__miraiNetwork) return;
  const MAX_ENTRIES = 200;
  const entries = [];
  const BACKGROUND_AFTER_MS = 5000;
  const running = new Map();
  let nextCallId = 0;
  const state = {
    lastActivity: Date.now(),
    // Requests running for more than 5 s (long polling, streams) count as background.
    get pending() {
      const now = Date.now();
      let foreground = 0;
      running.forEach((startedAt) => {
        if (now - startedAt <= BACKGROUND_AFTER_MS) foreground += 1;
      });
      return foreground;
    },
  };
  window.__miraiNetwork = state;

  const absolute = (address) => {
    try {
      return new URL(address, location.href).href;
    } catch (_) {
      return String(address);
    }
  };
  const begin = () => {
    nextCallId += 1;
    state.lastActivity = Date.now();
    running.set(nextCallId, state.lastActivity);
    return { id: nextCallId, perf: performance.now() };
  };
  const end = (entry, started) => {
    running.delete(started.id);
    state.lastActivity = Date.now();
    entry.durationMs = Math.round(performance.now() - started.perf);
    entry.at = state.lastActivity;
    entries.push(entry);
    if (entries.length > MAX_ENTRIES) entries.shift();
  };

  const originalFetch = window.fetch;
  if (originalFetch) {
    window.fetch = function (input, init) {
      const address = typeof input === 'string' ? input : (input && input.url) || String(input);
      const method = String((init && init.method) || (input && input.method) || 'GET').toUpperCase();
      const entry = { url: absolute(address), method, type: 'fetch', status: 0, size: null };
      const started = begin();
      return originalFetch.apply(this, arguments).then(
        (response) => {
          entry.status = response.status;
          const length = response.headers.get('content-length');
          entry.size = length ? Number(length) : null;
          end(entry, started);
          return response;
        },
        (error) => {
          entry.error = String((error && error.message) || error);
          end(entry, started);
          throw error;
        }
      );
    };
  }

  const originalOpen = XMLHttpRequest.prototype.open;
  const originalSend = XMLHttpRequest.prototype.send;
  XMLHttpRequest.prototype.open = function (method, address) {
    this.__miraiCall = { url: absolute(address), method: String(method).toUpperCase(), type: 'xhr', status: 0, size: null };
    return originalOpen.apply(this, arguments);
  };
  XMLHttpRequest.prototype.send = function () {
    const entry = this.__miraiCall;
    if (entry) {
      const started = begin();
      this.addEventListener('loadend', () => {
        entry.status = this.status;
        const length = this.getResponseHeader('content-length');
        if (length) entry.size = Number(length);
        else if (this.responseType === '' || this.responseType === 'text') entry.size = (this.responseText || '').length;
        if (!this.status) entry.error = 'failed or aborted';
        end(entry, started);
      });
    }
    return originalSend.apply(this, arguments);
  };

  const network = (clear, limit) => {
    const count = Math.max(1, Number(limit) || 50);
    const requests = entries.slice(-count);
    const total = entries.length;
    if (clear === 'true') entries.length = 0;
    return { url: location.href, pending: state.pending, total, cleared: clear === 'true', requests };
  };
  window.__mirai.network = network;
})();

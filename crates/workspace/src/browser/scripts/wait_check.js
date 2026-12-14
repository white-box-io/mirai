// The wait modes of browser_wait: waitCheck is one quick yes/no, waitFor watches the page until it is yes or time runs out.
(function () {
  if (!window.__mirai || window.__mirai.waitCheck) return;
  const isVisible = (element) => {
    if (!element) return false;
    const box = element.getBoundingClientRect();
    return box.width > 0 && box.height > 0 && getComputedStyle(element).visibility !== 'hidden';
  };
  const bodyText = () => (document.body ? document.body.innerText : '');
  const networkIdle = (idleMs) => {
    const state = window.__miraiNetwork || { pending: 0, lastActivity: 0 };
    const quietFor = Date.now() - state.lastActivity;
    return { ok: state.pending === 0 && quietFor >= idleMs, detail: state.pending + ' request(s) running, quiet for ' + quietFor + ' ms' };
  };

  const waitCheck = (mode, value, idleMs) => {
    switch (mode) {
      case 'load':
        return { ok: document.readyState === 'complete', detail: 'readyState ' + document.readyState };
      case 'selector':
        return { ok: isVisible(document.querySelector(value)), detail: value + ' not visible' };
      case 'gone':
        return { ok: !isVisible(document.querySelector(value)), detail: value + ' still visible' };
      case 'text':
        return { ok: bodyText().includes(value), detail: 'text not on the page' };
      case 'text_gone':
        return { ok: !bodyText().includes(value), detail: 'text still on the page' };
      case 'url':
        return { ok: location.href.includes(value), detail: 'url is ' + location.href };
      case 'network_idle':
        return networkIdle(Number(idleMs) || 500);
      default:
        return { error: 'unknown wait mode ' + mode };
    }
  };
  window.__mirai.waitCheck = waitCheck;

  // Waits inside the page: re-checks when the page changes (MutationObserver), loads or moves in history,
  // so Mirai does not ask again and again. Only "url" and "network_idle" also tick every 100 ms,
  // because pushState and the end of a quiet time raise no event. Answers { ok, detail } when done or timed out.
  const waitFor = (mode, value, idleMs, timeoutMs) => new Promise((resolve) => {
    let last = waitCheck(mode, value, idleMs);
    if (last.ok || last.error) return resolve(last);
    const observer = new MutationObserver(() => check());
    const events = [[window, 'load'], [window, 'popstate'], [window, 'hashchange'], [document, 'readystatechange']];
    let ticker = 0;
    let timer = 0;
    let finished = false;
    const finish = (result) => {
      if (finished) return;
      finished = true;
      observer.disconnect();
      events.forEach(([target, name]) => target.removeEventListener(name, check));
      clearInterval(ticker);
      clearTimeout(timer);
      resolve(result);
    };
    function check() {
      last = waitCheck(mode, value, idleMs);
      if (last.ok || last.error) finish(last);
    }
    observer.observe(document.documentElement, { subtree: true, childList: true, attributes: true, characterData: true });
    events.forEach(([target, name]) => target.addEventListener(name, check));
    if (mode === 'url' || mode === 'network_idle') ticker = setInterval(check, 100);
    timer = setTimeout(() => finish({ ok: false, detail: last.detail }), Number(timeoutMs) || 10000);
  });
  window.__mirai.waitFor = waitFor;
})();

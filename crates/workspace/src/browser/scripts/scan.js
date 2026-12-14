// Page sweep: one call, the agent's cursor visits every visible element at page speed (scrolling as it goes),
// flashes a ring plus a tiny tag, pins a red marker on each problem and counts live in a corner.
// At the end a heat map of the markers shows, and the report comes back with a design kit.
// Checks live in scan_checks.js, the design kit in scan_kit.js.
(() => {
  if (!window.__mirai || window.__mirai.scan || window.top !== window) return;

  const RING_DELAY_MS = 28;
  const MAX_RINGED = 140;
  const MAX_SWEEP_MS = 20000;
  const SCROLL_SETTLE_MS = 50;
  const HEAT_HOLD_MS = 2500;
  const RED = 'oklch(0.62 0.22 27)';
  const SKIP_TAGS = /^(SCRIPT|STYLE|NOSCRIPT|META|LINK|HEAD|TITLE|BR|SOURCE|TRACK|PATH|DEFS|TEMPLATE)$/;

  const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
  const isOurs = (node) => node.closest && node.closest('[data-mirai-presence], [data-mirai-guide]');

  const makeLayers = () => {
    document.querySelectorAll('[data-mirai-scan]').forEach((old) => old.remove());
    const pins = document.createElement('div');
    pins.setAttribute('data-mirai-presence', '');
    pins.setAttribute('data-mirai-scan', '');
    pins.style.cssText = 'position:absolute;left:0;top:0;width:100%;height:' + document.documentElement.scrollHeight + 'px;pointer-events:none;z-index:2147483645;overflow:hidden;';
    const counter = document.createElement('div');
    counter.setAttribute('data-mirai-presence', '');
    counter.setAttribute('data-mirai-scan', '');
    counter.style.cssText = 'position:fixed;top:12px;right:12px;z-index:2147483647;pointer-events:none;padding:4px 9px;border-radius:5px;font:500 11px/1.4 ui-monospace,"Geist Mono",Consolas,monospace;color:#eef0f3;background:oklch(0.22 0.02 260 / 0.94);box-shadow:0 6px 18px rgba(0,0,0,.3);';
    const tag = document.createElement('div');
    tag.setAttribute('data-mirai-presence', '');
    tag.setAttribute('data-mirai-scan', '');
    tag.style.cssText = 'position:fixed;left:0;top:0;z-index:2147483647;pointer-events:none;padding:1px 5px;border-radius:3px;font:500 10px/14px ui-monospace,"Geist Mono",Consolas,monospace;white-space:nowrap;opacity:0;';
    document.documentElement.append(pins, counter, tag);
    return { pins, counter, tag };
  };

  const pinIssue = (pins, box) => {
    const pin = document.createElement('div');
    pin.style.cssText = 'position:absolute;width:9px;height:9px;border-radius:50%;background:' + RED + ';border:1.5px solid #fff;box-shadow:0 1px 3px rgba(0,0,0,.35);left:' +
      Math.max(0, box.left + scrollX - 4) + 'px;top:' + Math.max(0, box.top + scrollY - 4) + 'px;';
    pins.appendChild(pin);
  };

  const heatMap = async (pins, issues) => {
    scrollTo({ top: 0, behavior: 'instant' });
    const heat = document.createElement('div');
    heat.setAttribute('data-mirai-presence', '');
    heat.setAttribute('data-mirai-scan', '');
    heat.style.cssText = 'position:absolute;inset:0;pointer-events:none;z-index:2147483644;transition:opacity 400ms;';
    issues.forEach((issue) => {
      const blob = document.createElement('div');
      blob.style.cssText = 'position:absolute;width:260px;height:260px;margin:-130px 0 0 -130px;border-radius:50%;background:radial-gradient(closest-side,oklch(0.62 0.22 27 / 0.35),transparent);left:' + issue.pageX + 'px;top:' + issue.pageY + 'px;';
      heat.appendChild(blob);
    });
    pins.appendChild(heat);
    await sleep(HEAT_HOLD_MS);
    heat.style.opacity = '0';
    await sleep(400);
    heat.remove();
  };

  const visibleElements = () =>
    [...document.body.querySelectorAll('*')].filter((element) => {
      if (SKIP_TAGS.test(element.tagName) || isOurs(element) || element.closest('svg') && element.tagName !== 'svg') return false;
      const box = element.getBoundingClientRect();
      if (box.width < 1 || box.height < 1) return false;
      const style = getComputedStyle(element);
      return style.visibility !== 'hidden' && style.display !== 'none' && Number(style.opacity) > 0;
    });

  const tagText = (element, style, box) => {
    const hexText = (color) => { const parts = (color.match(/[\d.]+/g) || []).map(Number); return parts.length < 3 ? '' : '#' + parts.slice(0, 3).map((part) => Math.round(part).toString(16).padStart(2, '0')).join(''); };
    return element.tagName.toLowerCase() + ' · ' + Math.round(parseFloat(style.fontSize)) + 'px · ' + hexText(style.color);
  };

  const flash = (presence, parts, element, style, box, issueCount) => {
    presence.show(element, true);
    parts.tag.textContent = tagText(element, style, box) + (issueCount ? ' · ' + issueCount + ' issue' + (issueCount > 1 ? 's' : '') : '');
    const hue = presence.current().hue;
    parts.tag.style.background = issueCount ? RED : presence.palette.soft(hue);
    parts.tag.style.color = issueCount ? '#fff' : presence.palette.ink();
    parts.tag.style.transform = 'translate(' + Math.min(Math.max(4, box.left), innerWidth - 220) + 'px,' + Math.max(4, box.top - 18) + 'px)';
    parts.tag.style.opacity = '1';
  };

  const needsScroll = (box) => box.bottom < 0 || box.top > innerHeight - 20;

  const scan = async () => {
    const presence = window.__miraiPresence;
    const { checkElement, selectorOf, reset } = window.__mirai.scanChecks;
    const kit = window.__mirai.scanKit.newKit(selectorOf);
    const parts = makeLayers();
    const started = performance.now();
    const issues = [];
    let checked = 0;
    let ringed = 0;
    reset();
    scrollTo({ top: 0, behavior: 'instant' });
    const elements = visibleElements();
    const drawCounter = () => { parts.counter.textContent = checked + ' checked · ' + issues.length + ' issues · ' + ((performance.now() - started) / 1000).toFixed(1) + ' s'; };
    for (const element of elements) {
      if (performance.now() - started > MAX_SWEEP_MS) break;
      let box = element.getBoundingClientRect();
      if (needsScroll(box)) {
        scrollTo({ top: Math.max(0, box.top + scrollY - 90), behavior: 'instant' });
        await sleep(SCROLL_SETTLE_MS);
        box = element.getBoundingClientRect();
      }
      const style = getComputedStyle(element);
      const found = checkElement(element, style, box);
      checked += 1;
      kit.add(element, style, box);
      if (found.length) {
        const selector = selectorOf(element);
        found.forEach((issue) => issues.push({ selector, ...issue, pageX: box.left + scrollX, pageY: box.top + scrollY }));
        pinIssue(parts.pins, box);
      }
      const hasContent = element.children.length === 0 || found.length;
      if (hasContent && ringed < MAX_RINGED && box.top >= 0 && box.bottom <= innerHeight) {
        ringed += 1;
        flash(presence, parts, element, style, box, found.length);
        drawCounter();
        await sleep(RING_DELAY_MS);
      } else if (checked % 20 === 0) {
        drawCounter();
      }
    }
    parts.tag.style.opacity = '0';
    drawCounter();
    const seconds = Number(((performance.now() - started) / 1000).toFixed(1));
    await heatMap(parts.pins, issues);
    setTimeout(() => parts.counter.remove(), 6000);
    const report = kit.finish();
    const byType = {};
    issues.forEach((issue) => { byType[issue.type] = (byType[issue.type] || 0) + 1; });
    return {
      checked, seconds, issueCount: issues.length, issuesByType: byType,
      issues: issues.map(({ pageX, pageY, ...issue }) => issue),
      tokensCss: report.tokensCss, tokens: report.tokens, components: report.components,
    };
  };

  window.__mirai.scan = scan;
})();

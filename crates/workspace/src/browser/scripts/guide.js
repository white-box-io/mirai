// Whisper guide: an agent coaches the person through the page. The explanation grows out of the agent's
// name pill under its cursor (no cards). The person clicks and types; a step finishes in the page itself
// (URL reached, value typed, target clicked, choice picked or → pressed) and the next one shows at once.
// Mirai reads what happened with guideEvents(). The queue lives in sessionStorage, so it survives reloads.
(() => {
  if (!window.__mirai || window.__mirai.guideSet || window.top !== window) return;

  const STORE_KEY = '__mirai_guide';
  const MISSING_AFTER_MS = 1500;
  const CHECK_EVERY_MS = 400;
  const WORD_DELAY_MS = 28;
  const MAX_WIDTH = 300;
  // The name pill sits at (16, 18) under the cursor and is 18px tall; the caption hangs right under it.
  const LABEL_LEFT = 16;
  const BELOW_LABEL = 36;
  const TONE_HUES = { good: 150, bad: 25, warn: 75, info: 230 };
  const UI_ATTRIBUTE = 'data-mirai-guide';
  const MONO = 'ui-monospace, "Geist Mono", "JetBrains Mono", Consolas, monospace';
  const SANS = '"Geist", "Inter", system-ui, sans-serif';

  const presence = () => window.__miraiPresence;
  const palette = () => presence().palette;

  let guide = load() || { active: false, steps: [], index: 0, agent: null, events: [], note: null };
  let caption = null;
  let checkTimer = 0;
  let missingSince = 0;
  let typingTimer = 0;
  let removeListeners = () => {};

  function load() {
    try {
      return JSON.parse(sessionStorage.getItem(STORE_KEY) || 'null');
    } catch (_) {
      return null;
    }
  }

  const save = () => {
    try {
      sessionStorage.setItem(STORE_KEY, JSON.stringify(guide));
    } catch (_) {}
  };

  const currentStep = () => guide.steps[guide.index] || null;

  const record = (type, extra) => {
    guide.events.push(Object.assign({ type, step: guide.index + 1, at: Date.now() }, extra || {}));
    if (guide.events.length > 100) guide.events.shift();
    save();
  };

  // CSS, XPath (leading /) or text=Visible label.
  const findTarget = (target) => {
    if (!target) return null;
    try {
      if (target.startsWith('/')) return document.evaluate(target, document, null, XPathResult.FIRST_ORDERED_NODE_TYPE, null).singleNodeValue;
      if (target.startsWith('text=')) {
        const label = target.slice(5).trim().toLowerCase();
        const candidates = [...document.querySelectorAll('a, button, label, [role=button], [role=link], [role=tab], [role=menuitem], summary, h1, h2, h3, li, span, div')];
        const matches = candidates.filter((element) => (element.innerText || '').trim().toLowerCase() === label);
        return matches.sort((first, second) => first.innerText.length - second.innerText.length)[0] || null;
      }
      return document.querySelector(target);
    } catch (_) {
      return null;
    }
  };

  const isOurs = (node) => node && node.closest && node.closest('[' + UI_ATTRIBUTE + ']');

  const element = (tag, css, text) => {
    const node = document.createElement(tag);
    if (css) node.style.cssText = css;
    if (text !== undefined) node.textContent = text;
    return node;
  };

  const copyable = (value, hue) => {
    const { soft, deep } = palette();
    const row = element('div', 'margin-top:6px;padding:5px 8px;border-radius:5px;cursor:pointer;display:flex;gap:8px;align-items:center;font:12px/1.45 ' + MONO + ';color:#eef0f3;background:' + deep(hue, 0.9) + ';border:1px solid ' + soft(hue, 0.25) + ';');
    const text = element('span', 'flex:1;word-break:break-all;', value);
    const hint = element('span', 'font-size:10.5px;color:' + soft(hue, 0.8) + ';', 'copy');
    row.append(text, hint);
    row.addEventListener('click', (event) => {
      event.stopPropagation();
      navigator.clipboard && navigator.clipboard.writeText(value);
      hint.textContent = 'copied';
      setTimeout(() => (hint.textContent = 'copy'), 1200);
    });
    return row;
  };

  const toneLine = (tone, title, text) => {
    const hue = TONE_HUES[tone] || TONE_HUES.info;
    const line = element('div', 'margin-top:6px;display:flex;gap:7px;align-items:baseline;font:12px/1.45 ' + SANS + ';color:#c9ccd3;');
    const dot = element('span', 'flex:none;width:6px;height:6px;border-radius:50%;transform:translateY(-1px);background:oklch(0.8 0.12 ' + hue + ');');
    const words = element('span');
    if (title) words.append(element('b', 'color:#eef0f3;font-weight:600;', title + (text ? ' ' : '')));
    if (text) words.append(document.createTextNode(text));
    line.append(dot, words);
    return line;
  };

  const typeOut = (target, text) => {
    const words = text.split(/(\s+)/);
    let shown = 0;
    clearTimeout(typingTimer);
    const next = () => {
      shown += 1;
      target.textContent = words.slice(0, shown).join('');
      if (shown < words.length) typingTimer = setTimeout(next, WORD_DELAY_MS);
    };
    next();
  };

  const isManual = (step) => !(step.expect && step.expect.url) && !step.value && !step.target && !(step.choices && step.choices.length);

  const buildCaption = (step, hue) => {
    const { soft } = palette();
    const box = element('div', 'position:absolute;left:' + LABEL_LEFT + 'px;top:' + BELOW_LABEL + 'px;width:max-content;max-width:' + MAX_WIDTH + 'px;box-sizing:border-box;padding:8px 11px 9px;' +
      'border-radius:0 7px 7px 7px;pointer-events:auto;color:#eef0f3;font:13px/1.5 ' + SANS + ';' +
      'background:oklch(0.22 0.02 ' + hue + ' / 0.96);border:1px solid ' + soft(hue, 0.3) + ';box-shadow:0 8px 24px rgba(0,0,0,.35);');
    box.setAttribute(UI_ATTRIBUTE, '');

    const head = element('div', 'display:flex;gap:8px;align-items:center;font:500 10.5px/1.6 ' + MONO + ';color:' + soft(hue) + ';');
    head.append(element('span', '', guide.index + 1 + ' / ' + guide.steps.length));
    if (step.confidence === 'low') head.append(element('span', 'color:oklch(0.82 0.12 75);', '· ' + (step.confidenceNote || 'page may differ')));
    box.append(head);

    const say = element('div', 'font-weight:550;margin-top:1px;');
    box.append(say);
    typeOut(say, step.say || '');
    if (step.detail) box.append(element('div', 'margin-top:2px;font-size:12.5px;color:#b9bdc6;', step.detail));

    if (guide.note) box.append(toneLine(guide.note.tone, '', guide.note.text));

    if (step.value) {
      if (step.valueLabel) box.append(element('div', 'margin-top:7px;font-size:11px;color:#9a9ea8;', step.valueLabel));
      box.append(copyable(step.value, hue));
    }
    for (const field of step.fields || []) {
      box.append(element('div', 'margin-top:7px;font-size:11px;color:#9a9ea8;', field.label));
      box.append(copyable(field.value, hue));
    }
    for (const note of step.notes || []) box.append(toneLine(note.tone, note.title, note.text));
    if (step.image) {
      const picture = element('img', 'display:block;margin-top:8px;max-width:100%;border-radius:5px;border:1px solid rgba(255,255,255,.08);');
      picture.src = step.image;
      box.append(picture);
      if (step.imageCaption) box.append(element('div', 'margin-top:3px;font-size:11px;color:#9a9ea8;', step.imageCaption));
    }
    if (step.links && step.links.length) {
      const links = element('div', 'margin-top:7px;display:flex;flex-wrap:wrap;gap:10px;font-size:12px;');
      for (const link of step.links) {
        const anchor = element('a', 'color:' + soft(hue) + ';text-decoration:underline;text-underline-offset:2px;', link.title);
        anchor.href = link.url;
        if (link.newTab) anchor.target = '_blank';
        links.append(anchor);
      }
      box.append(links);
    }
    if (step.choices && step.choices.length) {
      const row = element('div', 'margin-top:8px;display:flex;flex-wrap:wrap;gap:6px;');
      step.choices.forEach((choice, position) => {
        const primary = position === 0;
        const chip = element('span', 'cursor:pointer;padding:2px 9px;border-radius:999px;font:500 12px/1.6 ' + SANS + ';' +
          (primary ? 'background:' + soft(hue) + ';color:' + palette().ink(hue) + ';' : 'color:#dfe2e8;border:1px solid ' + soft(hue, 0.35) + ';'), choice);
        chip.addEventListener('click', (event) => {
          event.stopPropagation();
          record('answer', { answer: choice });
          finishStep();
        });
        row.append(chip);
      });
      box.append(row);
    }

    const keys = [isManual(step) ? '→ next' : '', 'esc close', '? stuck'].filter(Boolean).join('  ·  ');
    box.append(element('div', 'margin-top:8px;font:10.5px/1.4 ' + MONO + ';color:#7d818b;', keys));
    return box;
  };

  // The caption grows while its words type in, so it is placed again a few times a second.
  const PLACE_EVERY_MS = 250;
  let shownCursor = null;
  setInterval(() => {
    if (caption && caption.isConnected && shownCursor) placeCaption(shownCursor);
  }, PLACE_EVERY_MS);

  const flash = (text, tone) => {
    guide.note = { text, tone: tone || 'warn' };
    save();
    render();
  };

  const clearWatchers = () => {
    clearInterval(checkTimer);
    removeListeners();
    removeListeners = () => {};
  };

  const hideCaption = () => {
    clearTimeout(typingTimer);
    if (caption) caption.remove();
    caption = null;
  };

  const finishStep = () => {
    record('step_done');
    guide.index += 1;
    guide.note = null;
    missingSince = 0;
    if (guide.index >= guide.steps.length) {
      guide.active = false;
      record('finished');
      clearWatchers();
      hideCaption();
      save();
      return;
    }
    save();
    render();
  };

  const watchStep = (step) => {
    clearWatchers();
    const onClick = (event) => {
      if (isOurs(event.target)) return;
      const target = findTarget(step.target);
      if (step.target && !step.value && !(step.choices && step.choices.length)) {
        if (target && target.contains(event.target)) return finishStep();
        record('wrong_click', { clicked: (event.target.innerText || event.target.tagName || '').trim().slice(0, 60) });
        flash('Not that one — the highlighted ' + (target ? (target.innerText || target.tagName).trim().slice(0, 40) || 'element' : 'element') + '.', 'warn');
      }
    };
    const valueOf = (node) => (node.isContentEditable ? node.textContent : node.value) || '';
    const onInput = (event) => {
      if (!step.value || isOurs(event.target)) return;
      const target = findTarget(step.target);
      if (target && event.target !== target && !target.contains(event.target)) return;
      if (valueOf(event.target).trim() === step.value.trim()) {
        record('typed', { value: event.target.type === 'password' ? '•••' : step.value });
        finishStep();
      }
    };
    const onChange = (event) => {
      if (!step.value || isOurs(event.target)) return;
      const target = findTarget(step.target);
      if (target && event.target !== target) return;
      const typed = valueOf(event.target).trim();
      if (typed && typed !== step.value.trim()) {
        record('wrong_value', { value: event.target.type === 'password' ? '•••' : typed.slice(0, 80) });
        flash('Not quite — it should be exactly the value below.', 'warn');
      }
    };
    const onKey = (event) => {
      const typing = /input|textarea|select/i.test((event.target.tagName || '')) || event.target.isContentEditable;
      if (event.key === 'Escape') {
        record('closed');
        stop();
      } else if (!typing && event.key === 'ArrowRight' && isManual(step)) {
        finishStep();
      } else if (!typing && event.key === '?') {
        record('stuck');
        flash('Asked the agent for help…', 'info');
      } else {
        return;
      }
      event.preventDefault();
    };
    document.addEventListener('click', onClick, true);
    document.addEventListener('input', onInput, true);
    document.addEventListener('change', onChange, true);
    document.addEventListener('keydown', onKey, true);
    removeListeners = () => {
      document.removeEventListener('click', onClick, true);
      document.removeEventListener('input', onInput, true);
      document.removeEventListener('change', onChange, true);
      document.removeEventListener('keydown', onKey, true);
    };
    checkTimer = setInterval(() => {
      if (step.expect && step.expect.url && location.href.includes(step.expect.url)) return finishStep();
      if (!step.target) return;
      if (findTarget(step.target)) {
        missingSince = 0;
      } else if (!missingSince) {
        missingSince = Date.now();
      } else if (Date.now() - missingSince > MISSING_AFTER_MS && missingSince !== -1) {
        missingSince = -1;
        record('target_missing', { target: step.target });
      }
    }, CHECK_EVERY_MS);
  };

  // Keeps the caption on screen, measured from where the cursor ends up (not where it is mid-glide).
  // It hangs under the name pill when it fits; else it slides left and/or opens above the cursor.
  const EDGE = 8;
  function placeCaption(cursor) {
    const at = cursor.at || { x: 0, y: 0 };
    const width = caption.offsetWidth;
    const height = caption.offsetHeight;
    const left = Math.min(LABEL_LEFT, innerWidth - EDGE - width - at.x);
    const opensAbove = at.y + BELOW_LABEL + height > innerHeight - EDGE && at.y - height - 6 > EDGE;
    caption.style.left = left + 'px';
    caption.style.top = (opensAbove ? -height - 6 : BELOW_LABEL) + 'px';
    const attached = left === LABEL_LEFT && !opensAbove;
    cursor.label.style.borderBottomLeftRadius = attached ? '0' : '4px';
    caption.style.borderRadius = attached ? '0 7px 7px 7px' : '7px';
  }

  // Shows the current step: the agent's cursor at the target (or the middle) and the caption under its name.
  function render() {
    hideCaption();
    const step = currentStep();
    if (!guide.active || !step || !presence()) return;
    if (guide.agent) presence().setAgent(guide.agent);
    const target = findTarget(step.target);
    if (target) target.scrollIntoView({ block: 'center' });
    const cursor = target ? presence().show(target, true) : presence().showCentered();
    if (!cursor) return;
    caption = buildCaption(step, presence().current().hue);
    cursor.pointer.appendChild(caption);
    shownCursor = cursor;
    placeCaption(cursor);
    watchStep(step);
  }

  function stop() {
    guide.active = false;
    clearWatchers();
    hideCaption();
    save();
  }

  // From Mirai: steps (JSON text), mode set|append, an optional note and its tone.
  const guideSet = (stepsJson, mode, noteText, tone) => {
    const steps = stepsJson ? JSON.parse(stepsJson) : null;
    if (steps) {
      if (mode === 'append' && guide.active) {
        guide.steps = guide.steps.concat(steps);
      } else {
        guide.steps = steps;
        guide.index = 0;
        guide.events = [];
      }
      guide.active = guide.steps.length > guide.index;
    }
    guide.agent = presence() ? presence().current() : null;
    guide.note = noteText ? { text: noteText, tone: tone || 'info' } : steps ? null : guide.note;
    save();
    render();
    return { ok: true, url: location.href, step: guide.index + 1, total: guide.steps.length };
  };

  // Everything since the last call, plus where the guide stands.
  const guideEvents = () => {
    const events = guide.events;
    guide.events = [];
    save();
    const step = currentStep();
    return { events, active: guide.active, step: guide.index + 1, total: guide.steps.length, say: step ? step.say : null, url: location.href };
  };

  const guideClear = () => {
    stop();
    guide = { active: false, steps: [], index: 0, agent: null, events: [], note: null };
    save();
    return { cleared: true };
  };

  Object.assign(window.__mirai, { guideSet, guideEvents, guideClear });

  // After a reload or a link: tell Mirai, and pick up where the guide was.
  if (guide.active) {
    record('nav', { url: location.href });
    const resume = () => setTimeout(render, 300);
    if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', resume);
    else resume();
  }
})();

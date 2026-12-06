// 작은 DOM 도우미. h('div.cls', {onclick}, '글', child)
export function h(tag, attrs, ...kids) {
  const [name, ...cls] = tag.split('.');
  const el = document.createElement(name || 'div');
  if (cls.length) el.className = cls.join(' ');
  for (const [k, v] of Object.entries(attrs || {})) {
    if (v == null || v === false) continue;
    if (k.startsWith('on')) el.addEventListener(k.slice(2), v);
    else if (k === 'class') el.className = (el.className + ' ' + v).trim();
    else if (k === 'value') el.value = v;
    else if (k === 'checked') el.checked = !!v;
    else if (k === 'style' && typeof v === 'object') Object.assign(el.style, v);
    else el.setAttribute(k, v === true ? '' : v);
  }
  add(el, kids);
  return el;
}

function add(el, kids) {
  for (const k of kids) {
    if (k == null || k === false) continue;
    if (Array.isArray(k)) add(el, k);
    else el.append(k instanceof Node ? k : document.createTextNode(String(k)));
  }
}

// 대화 창(어둡게 덮은 판 + 창). close가 있으면 바깥 누르기ㆍEsc로 부른다. 없으면 단추로만 닫힌다.
export function dlg(cls, close, ...kids) {
  return h('div.dim', { onclick: close && ((e) => { if (e.target === e.currentTarget) close(); }) },
    h('div.dlg' + cls, { role: 'dialog', onkeydown: close && ((e) => { if (e.key === 'Escape') close(); }) }, kids));
}

const NS = 'http://www.w3.org/2000/svg';
export function icon(name) {
  const s = document.createElementNS(NS, 'svg');
  s.setAttribute('class', 'ic');
  s.setAttribute('aria-hidden', 'true');
  const u = document.createElementNS(NS, 'use');
  u.setAttribute('href', '#i-' + name);
  s.append(u);
  return s;
}

// 그림 + 옆 이름 단추(⑤ 5번).
// yyyyMMdd → 「2026. 10. 8.」. 날짜가 아니면 빈 글.
export function dotted(d) {
  return d && /^\d{8}$/.test(d) ? `${d.slice(0, 4)}. ${+d.slice(4, 6)}. ${+d.slice(6)}.` : '';
}

export function btn(ic, text, onclick, attrs = {}) {
  return h('button.b', { type: 'button', onclick, ...attrs }, ic ? icon(ic) : null, h('span', {}, text));
}

// 키보드로도 누를 수 있는 줄(Tab으로 가서 Enter나 빈칸). 다시 그린 뒤에도 같은 줄에 커서를 둔다.
export function press(key, fn) {
  const go = () => {
    fn();
    if (document.activeElement === document.body) document.querySelector(`[data-k="${key}"]`)?.focus();
  };
  return {
    tabindex: '0', role: 'button', 'data-k': key, onclick: go,
    onkeydown: (e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); e.stopPropagation(); go(); } },
  };
}

export function load(key, dflt) {
  try {
    const v = localStorage.getItem('od.' + key);
    return v == null ? dflt : JSON.parse(v);
  } catch {
    return dflt;
  }
}

export function keep(key, v) {
  try {
    localStorage.setItem('od.' + key, JSON.stringify(v));
  } catch {
    // 저장소를 못 써도 이번 실행에서는 그대로 된다.
  }
}

// 칸마다 잠깐 모았다 보내는 입력. 다른 일(저장ㆍ되돌리기ㆍ닫기 …)을 하기 전에 flushAll로 먼저 보낸다.
const pending = new Map();
export function later(key, fn, ms = 300) {
  clearTimeout(pending.get(key)?.t);
  const run = () => { pending.delete(key); return fn(); };
  pending.set(key, { t: setTimeout(run, ms), run });
}
export async function flushAll() {
  const all = [...pending.values()];
  pending.clear();
  for (const x of all) {
    clearTimeout(x.t);
    await x.run();
  }
}

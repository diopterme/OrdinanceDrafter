// 「다른 시군 같은 조」(⑥ 7번): 고른 줄의 조를 다른 시군은 어떻게 썼나 따로 연 창에서 보기만 한다.
// 이름 낱말로 한 번 찾아 그 조례가 있는 시군을 보이고, 고른 시군만 하나씩 받아 본다(시군마다 조례 3건까지).
import { h, dlg, load, keep } from './dom.js';
import { st, toast } from './app.js';
import { call } from './bridge.js';

let s = null;

function close() {
  if (s) s.stop = true;
  s = null;
  document.getElementById('layer').replaceChildren();
}

function draw() {
  if (!s) return;
  const layer = document.getElementById('layer');
  const keepScroll = layer.querySelector('.simres')?.scrollTop;
  layer.replaceChildren(dlg('.sim', close,
    h('h3', {}, '다른 시군 같은 조'),
    s.jo ? h('p.say', {}, `${s.jo.label}${s.jo.title ? `(${s.jo.title})` : ''}를 다른 시군은 어떻게 썼는지 봅니다. 보기만 하고 고치는 칸에는 넣지 않습니다.`) : null,
    body(),
    h('div.row', {}, h('button.b', { type: 'button', onclick: close }, '닫기'))));
  const res = layer.querySelector('.simres');
  if (res && keepScroll) res.scrollTop = keepScroll;
}

function body() {
  if (s.err) return h('p.empty', {}, s.err);
  if (!s.areas) return h('p.empty', {}, '국가법령정보센터에서 같은 이름의 조례가 있는 시군을 찾는 중…');
  if (!s.areas.length) return h('p.empty', {}, s.why || `「${s.keyword}」로 찾은 다른 시군 조례가 없습니다.`);
  return h('div.simbody', {}, picker(), results());
}

// 「경상북도 봉화군」 → 「경상북도」. 시ㆍ도 자체 조례(「경상북도」)는 그 묶음 맨 앞.
const sidoOf = (area) => area.split(' ')[0];

// 시ㆍ도마다 묶는다. 나온 차례(가나다)를 지키고, 우리 시ㆍ도를 맨 앞에.
function bySido(list) {
  const groups = new Map();
  for (const a of list) {
    const k = sidoOf(a.area);
    if (!groups.has(k)) groups.set(k, []);
    groups.get(k).push(a);
  }
  return [...groups].sort(([x], [y]) => (y === s.home) - (x === s.home));
}

function toggle(set, keys, on) {
  for (const k of keys) on ? set.add(k) : set.delete(k);
  draw();
}

function group([sido, list]) {
  const keys = list.map((a) => a.area);
  const n = keys.filter((k) => s.picked.has(k)).length;
  const open = !!s.filter || s.open.has(sido);
  const all = h('input', { type: 'checkbox', title: `${sido} 모두 고르기`, checked: n === keys.length, onchange: (e) => toggle(s.picked, keys, e.target.checked) });
  all.indeterminate = n > 0 && n < keys.length;
  return h('div.simgrp', {},
    h('div.simsido', {},
      all,
      h('button.simfold', { type: 'button', 'aria-expanded': String(open), onclick: () => toggle(s.open, [sido], !s.open.has(sido)) },
        (open ? '▾ ' : '▸ ') + sido, h('small', {}, n ? ` ${n}/${keys.length}` : ` ${keys.length}`))),
    open ? list.map((a) => h('label', { title: a.title },
      h('input', { type: 'checkbox', checked: s.picked.has(a.area), onchange: (e) => toggle(s.picked, [a.area], e.target.checked) }),
      h('span', {}, a.area === sido ? `${sido} (도ㆍ시 자체)` : a.area.slice(sido.length + 1), h('small', {}, a.title)))) : null);
}

function picker() {
  const shown = s.areas.filter((a) => !s.filter || a.area.includes(s.filter) || a.title.includes(s.filter));
  const n = s.picked.size;
  return h('div.simpick', {},
    h('input', { type: 'search', placeholder: '시군 이름으로 거르기', value: s.filter, oninput: (e) => { s.filter = e.target.value; draw(); document.querySelector('.simpick input')?.focus(); } }),
    h('div.simlist', {}, bySido(shown).map(group)),
    h('p.say', {}, `${s.areas.length}곳 중 ${n}곳 골랐습니다. 한 곳마다 조례를 3건까지 받아 봅니다.`),
    s.busy
      ? h('div.rvbusy', { role: 'status' }, h('span', {}, `${s.done}/${s.total}`), h('progress', { max: s.total, value: s.done }),
        h('button.b.small', { type: 'button', onclick: () => { s.stop = true; draw(); } }, '중지'))
      : h('button.b.p', { type: 'button', disabled: !n, onclick: run }, '닮은 조 찾기'));
}

function results() {
  if (!s.results.length) return h('div.simres', {}, h('p.empty', {}, '왼쪽에서 시군을 고르고 「닮은 조 찾기」를 누르세요. 고른 시군은 다음에도 기억합니다.'));
  return h('div.simres', {}, s.results.map((r) => h('section.simarea', {},
    h('h4', {}, r.area, r.found ? h('small', {}, ` 「${r.found.title}」`) : null),
    r.err ? h('p.empty', {}, r.err)
      : !r.found ? h('p.empty', {}, '같은 조례를 찾지 못했습니다(이름ㆍ짜임이 많이 다르면 못 찾습니다).')
        : r.found.articles.map((a) => h('div.simart', {}, h('b', {}, a.label + (a.title ? `(${a.title})` : '')), h('div.simtext', {}, a.text))))));
}

async function run() {
  const me = s;
  me.busy = true;
  me.stop = false;
  me.results = [];
  const list = me.areas.map((a) => a.area).filter((a) => me.picked.has(a));
  keep('simAreas', list);
  me.total = list.length;
  me.done = 0;
  draw();
  for (const area of list) {
    if (s !== me || me.stop) break;
    try {
      me.results.push(await call('sim_area', { id: me.id, area }));
    } catch (e) {
      me.results.push({ area, err: String(e) });
    }
    me.done++;
    draw();
  }
  me.busy = false;
  draw();
}

export async function openSimilar() {
  if (st.sel == null) return toast('고치는 칸에서 조 안의 줄을 먼저 고르세요');
  s = { id: st.sel, picked: new Set(load('simAreas', [])), open: new Set(), filter: '', results: [] };
  const me = s;
  draw();
  try {
    const r = await call('sim_areas', { id: me.id });
    Object.assign(me, r);
    const have = new Set(r.areas.map((a) => a.area));
    me.picked = new Set([...me.picked].filter((a) => have.has(a)));
    // 우리 시ㆍ도와 전에 고른 시군이 있는 시ㆍ도만 펼쳐 둔다.
    me.open = new Set([r.home, ...[...me.picked].map(sidoOf)].filter(Boolean));
  } catch (e) {
    me.err = String(e);
  }
  if (s === me) draw();
}

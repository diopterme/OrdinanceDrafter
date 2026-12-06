// 서류 만들기(④ 1~6): 카드 넷 → 값 칸 | 서류 모양 → 한글 파일 만들기.
import { h, dlg, btn, later, flushAll, dotted } from './dom.js';
import { st, act, render, toast } from './app.js';
import { call, pick } from './bridge.js';

function cardState(c) {
  if (c.missing) return h('span.warn', {}, `⚠ ${c.missing}개 빔`);
  if (c.made) return h('span.ok', {}, `${+c.made.slice(4, 6)}. ${+c.made.slice(6)}. 만듦`);
  return h('span.muted', {}, '아직 안 만듦');
}

function cards(d) {
  const office = d.names.office || '○○군청';
  const council = d.names.council || '○○군의회';
  const card = (doc, name) => {
    const c = d.cards.find((x) => x.doc === doc);
    return h('button.dcard' + (d.doc === doc ? '.on' : ''), { type: 'button', onclick: () => act('doc_pick', { doc }) }, h('b', {}, name), cardState(c));
  };
  return h('div.dcards', {},
    h('span'), h('b.ch', {}, office), h('b.ch', {}, council),
    h('b.rh', {}, '입법예고'), card('office_notice', '입법예고문'), card('council_notice', '의회 입법예고문'),
    h('b.rh', {}, '의안'), card('office_bill', '단체장 제출 의안'), card('council_bill', '의원 발의 의안'));
}

function input(f) {
  const send = (val) => later(f.key, () => act('doc_set', { key: f.key, value: val }));
  const common = { 'data-id': 'doc', 'data-f': f.key, onfocus: () => glow(f) };
  if (f.kind === 'date') {
    const iso = /^\d{8}$/.test(f.value) ? `${f.value.slice(0, 4)}-${f.value.slice(4, 6)}-${f.value.slice(6)}` : '';
    return h('input', { ...common, type: 'date', value: iso, onchange: (e) => act('doc_set', { key: f.key, value: e.target.value.replaceAll('-', '') }) });
  }
  if (f.kind === 'lines') return h('textarea', { ...common, rows: 3, value: f.value, oninput: (e) => send(e.target.value) });
  return h('input', { ...common, value: f.value, oninput: (e) => send(e.target.value) });
}

function fieldRow(f) {
  const tag = f.src === 'settings' ? h('small.src', {}, '설정에서 옴') : f.src === 'auto' ? h('small.src', {}, '다른 서류에서 옴') : null;
  return h('label.fr' + (f.src ? '.from' : ''), {},
    h('span.fl', {}, f.label, f.later ? h('small.later', {}, '나중에 매겨도 됨') : null),
    input(f),
    h('span.fh', {}, tag, f.hint));
}

// 값 칸을 누르면 서류의 그 자리가 노랗게(④ 2번).
function glow(f) {
  const want = [f.value, dotted(f.value)].filter((x) => x && x.trim().length > 1);
  document.querySelectorAll('.dprev .lit').forEach((e) => e.classList.remove('lit'));
  const hits = [...document.querySelectorAll('.dprev [data-k]')].filter((e) => e.dataset.k === f.key.split('.').pop() || want.some((w) => e.textContent.includes(w)));
  hits.forEach((e) => e.classList.add('lit'));
  hits[0]?.scrollIntoView({ block: 'nearest' });
}

function itemLines(items) {
  return items.map((l) => {
    const pad = l.length - l.trimStart().length;
    return h('p', { 'data-k': 'item', style: { paddingLeft: pad * 0.5 + 'em' } }, l.trim());
  });
}

function preview(d) {
  const p = d.preview;
  if (d.doc.endsWith('notice')) {
    return h('div.doc.dprev', {},
      h('p', { 'data-k': 'no' }, p.number),
      h('p.dt', {}, p.title), p.proposer ? h('p.c', {}, p.proposer) : null,
      h('p.lead', {}, p.intro),
      itemLines(p.items),
      h('p.c', { 'data-k': 'date' }, p.date), h('p.c.b', {}, p.signer));
  }
  return h('div.doc.dprev', {},
    h('div.billbox', {}, h('div', { 'data-k': 'no' }, '의안번호', h('br'), p.billNo || ' '), h('div', {}, p.box.map((l) => h('p', { 'data-k': 'date' }, l)))),
    h('p.dt', {}, p.title), p.proposer ? h('p.c', {}, p.proposer) : null,
    itemLines(p.items));
}

function dialog(...kids) {
  const layer = document.getElementById('layer');
  const close = () => layer.replaceChildren();
  layer.replaceChildren(dlg('', close, kids));
  return close;
}

async function make(d) {
  const empties = await call('doc_check', { doc: d.doc }).catch((e) => { toast(e); return null; });
  if (!empties) return;
  if (empties.length) {
    const go = await new Promise((done) => {
      const close = dialog(
        h('h3', {}, '빈 곳이 있습니다'),
        h('ul.elist', {}, empties.map((e) => h('li', {}, e.label, e.later ? h('small.later', {}, ' 나중에 매겨도 됨') : null))),
        h('div.row', {},
          h('button.b', { onclick: () => { close(); done(false); } }, '채우러 가기'),
          h('button.b.p', { onclick: () => { close(); done(true); } }, '빈칸으로 만들기')));
    });
    if (!go) {
      const first = empties.find((e) => !e.later) || empties[0];
      if (first.key === 'settings.local') st.settingsOpen = true;
      if (first.key === 'reason') st.place = 'reason';
      render();
      document.querySelector(`[data-f="${first.key}"]`)?.focus();
      return;
    }
  }
  const { name, dir } = await call('doc_name', { doc: d.doc });
  const path = await pick('hwpx', name, dir);
  if (!path) return;
  const v = await act('doc_make', { doc: d.doc, path });
  if (v?.made) madeDialog(v.made.files, v.made.notes);
}

// 결과 칸ㆍ고치는 칸의 「한글로 저장」. what: amend(개정문ㆍ조례안) | table(대비표) | text(고친 뒤 전문).
export async function savePart(what) {
  try {
    await flushAll();
    const { name, dir } = await call('part_name', { what });
    const path = await pick('hwpx', name, dir);
    if (!path) return;
    const r = await call('part_make', { what, path });
    madeDialog(r.files, r.notes);
  } catch (e) {
    toast(e);
  }
}

function madeDialog(files, notes) {
  const forms = files.length - 1;
  const folder = files[0].replace(/[\\/][^\\/]*$/, '');
  const close = dialog(
    h('h3', {}, '다 만들었습니다'),
    h('p', {}, `한글 파일 1개${forms ? ` + 별지 서식 ${forms}개` : ''}`),
    h('p.say', {}, files[0]),
    notes.length ? h('ul.elist.notes', {}, notes.map((n) => h('li', {}, n))) : null,
    h('div.row', {},
      h('button.b.p', { onclick: () => { call('open_made', { path: files[0] }).catch(toast); close(); } }, '한글로 열기'),
      h('button.b', { onclick: () => { call('open_made', { path: folder }).catch(toast); close(); } }, '폴더 열기'),
      h('button.b', { onclick: () => close() }, '닫기')));
}

export function renderDocs(v) {
  const d = v.docs;
  const needLocal = !d.local;
  const left = h('div.pane.form', {},
    h('div.ph', {}, h('span.pc.main', {}, '서류 만들기')),
    h('div.fscroll', {},
      cards(d),
      needLocal ? h('p.warnline', {}, '⚠ 설정에서 「지역」을 먼저 적어 주세요. ', h('button.b.small', { onclick: () => { st.settingsOpen = true; render(); } }, '설정 열기')) : null,
      h('div.fields', {}, d.fields.map(fieldRow)),
      h('p.say', {}, '제안이유ㆍ주요내용은 「제안이유」 자리에서 적은 것이 모든 서류에 들어갑니다. 회색 칸은 설정이나 다른 서류에서 온 값이고, 이 작업에서만 바꿀 수 있습니다.')));
  const right = h('div.pane.result', {},
    h('div.ph', {}, h('span.pc.main', {}, '서류 모양'),
      h('div.tabs', {}, btn('doc', '한글로 열어 보기', () => call('doc_preview', { doc: d.doc }).catch(toast), { class: 'small', title: '미리 보기용 임시 한글 파일을 엽니다. 한글이 깔린 컴퓨터에서만 보입니다' }))),
    h('div.res-scroll', {}, preview(d)),
    h('div.makebar', {}, d.preview.warnings.length ? h('span.warn', {}, '⚠ ' + d.preview.warnings[0]) : h('span'), btn('doc', '한글 파일 만들기', () => make(d), { class: 'p big' })));
  return h('div.split', {}, left, right);
}

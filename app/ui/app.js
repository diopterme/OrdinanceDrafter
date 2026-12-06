import { call, pick, onCloseRequested, quit } from './bridge.js';
import { h, dlg, press, load, keep, flushAll } from './dom.js';
import { renderBody, keyNav, fit, alignMerged, toolbar, openFind } from './editor.js';
import { menuBar, focusMenu } from './menu.js';
import { renderHome } from './home.js';
import { renderAddenda, renderAnnex, renderReason } from './places.js';
import { renderDocs } from './docs.js';
import { renderSettings, renderFirst, applyLook, wheelFont } from './settings.js';

// 화면 상태. v = Rust가 돌려준 「보일 것 전부」.
export const st = {
  v: null,
  sel: null,
  focus: null,
  place: 'body',
  showCur: load('showCur', true),
  curLine: load('curLine', true),
  tocOpen: load('tocOpen', true),
  find: null,
  result: 'amend',
  mode: 'write',
  review: null,
  revs: null,
  home: { found: null, recent: [] },
};

const WORK_NAME = { Partial: '일부개정', Full: '전부개정', Repeal: '폐지', Enactment: '제정' };
const PLACES = [
  ['body', '본문'],
  ['addenda', '부칙'],
  ['annex', '별표ㆍ서식'],
  ['reason', '제안이유'],
  ['docs', '서류 만들기'],
];

function today() {
  const d = new Date();
  const p = (n) => String(n).padStart(2, '0');
  return `${d.getFullYear()}${p(d.getMonth() + 1)}${p(d.getDate())}`;
}

let toastTimer;
export function toast(msg) {
  const el = document.getElementById('toast') || document.body.appendChild(h('div', { id: 'toast' }));
  el.textContent = String(msg);
  el.className = 'show';
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (el.className = ''), 4000);
}

// 이 명령 뒤에는 칸에 친 글을 다시 넣지 않는다(서버 값이 맞다).
// 되살리기ㆍ쉬운 말 바꾸기는 커서가 있는 칸의 글을 서버가 바꾼다(맥 창은 단추를 눌러도 커서가 칸에 남는다).
const FRESH = new Set(['undo', 'redo', 'replace_all', 'draft_points', 'recover', 'open', 'restore', 'ease_fix', 'fix_many']);

// 명령을 보내고, 돌아온 「보일 것」으로 다시 그린다. 아직 안 보낸 입력을 먼저 보낸다.
export async function act(cmd, args = {}) {
  await flushAll();
  try {
    const v = await call(cmd, args);
    if (v && v.settings) {
      st.settings = v.settings;
      applyLook(v.settings);
    }
    if (v && v.meta) {
      // 다른 작업으로 바뀌면 붙여 두었던 글 모드는 버린다.
      if (['open', 'begin', 'new', 'recover'].includes(cmd)) {
        st.textMode = null;
        st.review = null;
        st.revs = null;
        // 앞 작업에서 보던 자리(서류 만들기 등)가 아니라 본문부터 연다.
        st.place = 'body';
        st.result = 'amend';
        st.find = null;
      }
      st.v = v;
      if (v.focus) {
        st.sel = v.focus;
        st.focus = v.focus;
      }
    }
    render(!FRESH.has(cmd));
    return v;
  } catch (e) {
    toast(e);
    return null;
  }
}

export async function goHome() {
  await flushAll();
  if (st.v?.meta.dirty && !(await askSave())) return;
  await call('close');
  st.v = null;
  st.sel = null;
  st.home.found = null;
  await refreshHome();
}

export async function refreshHome() {
  try {
    const r = await call('home', { today: today() });
    st.home.recent = r.recent;
    st.version = r.version;
    st.settings = r.settings;
    st.needSetup = r.needSetup;
    st.recover = r.recover;
    applyLook(r.settings);
  } catch (e) {
    toast(e);
  }
  render();
}

export async function save(as = false) {
  if (!st.v) return false;
  await flushAll();
  let path = null;
  if (as || !st.v.meta.fileName) {
    const name = (st.v.meta.title || '작업') + '.ordinance';
    path = await pick('save', name);
    if (!path) return false;
  }
  return !!(await act('save', path ? { path } : {}));
}

// 저장 안 한 고침이 있을 때. true면 계속 진행.
function askSave() {
  return new Promise((done) => {
    const close = (v) => {
      layer.replaceChildren();
      done(v);
    };
    const layer = document.getElementById('layer');
    layer.replaceChildren(
      dlg('', null,
        h('h3', {}, '저장할까요?'),
        h('p', {}, '저장하지 않은 고침이 있습니다.'),
        h('div.row', {},
          h('button.b.p', { onclick: async () => close(await save()) }, '저장'),
          h('button.b', { onclick: () => close(true) }, '저장 안 함'),
          h('button.b', { onclick: () => close(false) }, '취소'))));
  });
}

function nav(v) {
  if (!st.tocOpen) return h('nav.toc.closed', {}, h('button.b.small', { title: '차례 펴기', onclick: () => { st.tocOpen = true; keep('tocOpen', true); render(); } }, '▶'));
  const items = PLACES.map(([key, name]) => {
    const on = st.place === key;
    const warn = !!st.review?.items.some((n) => n.place === key);
    let sub = '';
    if (key === 'body') sub = v.meta.work === 'Repeal' ? '전부 폐지' : v.meta.changedJo ? `${v.meta.changedJo}개 조 바뀜` : '바뀐 조 없음';
    if (key === 'addenda') sub = warn ? '⚠ 채울 곳 있음' : `${v.addendum.items.length + 1}개 조`;
    if (key === 'annex') sub = v.annexes.length ? `${v.annexes.length}개` + (v.annexes.some((a) => a.status !== 'same') ? ', 바뀜' : '') : '없음';
    if (key === 'reason') sub = v.proposal.reason.trim() ? '적음' : '비었음';
    if (key === 'docs') {
      const c = v.docs.cards.find((x) => x.doc === v.docs.doc);
      sub = c.missing ? `⚠ ${c.missing}개 빔` : c.made ? '만듦' : '';
    }
    const row = h('div.nv' + (on ? '.on' : ''), press('nv-' + key, () => { st.place = key; render(); }), h('span', {}, name), sub ? h('small', {}, sub) : null);
    if (key !== 'body' || v.meta.work === 'Repeal') return row;
    const jos = v.blocks.map((b) => {
      const l = b.lines[0];
      const name = [l.label, l.title].filter(Boolean).join(' ') || '(글)';
      return h('div.nj' + (b.changed ? '.ch' : '') + (b.lines.some((x) => x.id === st.sel) ? '.on' : ''),
        press('nj-' + b.id, () => { st.place = 'body'; st.sel = l.id; render(); scrollToSel(); }),
        b.changed ? h('i', {}, '●') : null, name);
    });
    return [row, h('div.jos', {}, jos)];
  });
  return h('nav.toc', {}, h('button.b.small.fold', { title: '차례 접기', onclick: () => { st.tocOpen = false; keep('tocOpen', false); render(); } }, '◀ 접기'), items);
}

export function scrollToSel() {
  requestAnimationFrame(() => document.querySelector(`.ln[data-id="${st.sel}"]`)?.scrollIntoView({ block: 'center' }));
}

function work(v) {
  const draw = { body: renderBody, addenda: renderAddenda, annex: renderAnnex, reason: renderReason, docs: renderDocs }[st.place];
  const body = draw(v);
  return h('div.work', {}, st.place === 'body' ? toolbar(v) : null, h('div.main' + (st.tocOpen ? '' : '.folded'), {}, nav(v), body));
}

export function render(keepTyped = true) {
  // 한글을 조합하는 중에 칸을 새로 만들면 글자가 깨진다. 조합이 끝나면 그린다.
  if (composing) {
    renderLater = true;
    return;
  }
  const app = document.getElementById('app');
  // 고치는 중인 칸: 다시 그린 뒤에도 친 글과 커서를 그대로 둔다.
  const a = document.activeElement;
  const keepField = a && a.dataset && a.dataset.f ? { id: a.dataset.id, f: a.dataset.f, value: a.value, s: a.selectionStart, e: a.selectionEnd } : null;
  const tops = SCROLLERS.map((q) => document.querySelector(q)?.scrollTop);
  app.replaceChildren(menuBar(), st.v ? work(st.v) : h('div.homescroll', {}, renderHome()));
  if (st.settingsOpen) app.append(renderSettings());
  else if (!st.v && st.needSetup && !st.firstDone) app.append(renderFirst());
  else if (!st.v && st.recover) app.append(recoverDialog());
  // 글 칸 높이를 먼저 맞춘 뒤 스크롤을 되돌린다. 칸이 한 줄 높이일 때 되돌리면 끝까지 못 내려가 화면이 튄다.
  document.querySelectorAll('input.ti:not(.big)').forEach(fit);
  document.querySelectorAll('.ln.merged').forEach(alignMerged);
  document.querySelectorAll('textarea.tx').forEach(grow);
  SCROLLERS.forEach((q, i) => {
    const el = document.querySelector(q);
    if (el && tops[i] != null) el.scrollTop = tops[i];
  });
  let target = null;
  if (st.focus != null) {
    target = document.querySelector(`[data-id="${st.focus}"][data-f]`);
    st.focus = null;
  } else if (keepField) {
    target = document.querySelector(`[data-id="${keepField.id}"][data-f="${keepField.f}"]`);
    if (target && keepTyped) target.value = keepField.value;
    // 날짜 칸 등은 커서 자리가 없다.
    if (target && target.selectionStart != null && keepField.s != null) {
      const n = target.value.length;
      target.setSelectionRange(Math.min(keepField.s, n), Math.min(keepField.e, n));
    }
  }
  if (target) target.focus({ preventScroll: !!keepField });
  // 처음 화면에서는 바로 칠 수 있게 커서를 넣어 둔다.
  if (!target && !st.v && document.activeElement === document.body) {
    const first = document.querySelector('.dlg.first input') || document.querySelector('#findname');
    if (first) {
      first.focus();
      first.setSelectionRange(first.value.length, first.value.length);
    }
  }
}

// 다시 그려도 제자리를 지킬 스크롤 칸들.
const SCROLLERS = ['.edit-scroll', '.res-scroll', '.toc', '.fscroll', '.cur-all'];

let composing = false;
let renderLater = false;
document.addEventListener('compositionstart', () => (composing = true));
document.addEventListener('compositionend', () => {
  composing = false;
  if (renderLater) {
    renderLater = false;
    render();
  }
});

export function grow(t) {
  t.style.height = 'auto';
  t.style.height = t.scrollHeight + 'px';
}

document.addEventListener('keydown', (e) => {
  const mod = e.ctrlKey || e.metaKey;
  // 글 모드 글 칸에서는 되돌리기ㆍ찾기를 글 칸 것으로 쓴다.
  if (mod && st.textMode && e.target.dataset?.id === 'textmode' && 'zyf'.includes(e.key.toLowerCase())) return;
  if (mod && e.key.toLowerCase() === 's') {
    e.preventDefault();
    save(e.shiftKey);
  } else if (st.v && mod && e.key.toLowerCase() === 'z') {
    e.preventDefault();
    act(e.shiftKey ? 'redo' : 'undo');
  } else if (st.v && mod && e.key.toLowerCase() === 'f') {
    e.preventDefault();
    openFind();
  } else if (mod && e.key.toLowerCase() === 'o') {
    e.preventDefault();
    pick('open').then((p) => p && act('open', { path: p }));
  } else if (mod && e.key.toLowerCase() === 'q') {
    e.preventDefault();
    quitApp();
  } else if (e.key === 'F10') {
    e.preventDefault();
    focusMenu();
  } else if (st.v && mod && e.key.toLowerCase() === 'y') {
    e.preventDefault();
    act('redo');
  } else if (st.v && st.place === 'body') {
    keyNav(e);
  }
});

window.addEventListener('wheel', wheelFont, { passive: false });

// 갑자기 꺼진 뒤 다시 켰을 때(④ 6번).
function recoverDialog() {
  const r = st.recover;
  const done = async (yes) => {
    st.recover = null;
    if (yes) await act('recover');
    else { await call('discard_recover'); render(); }
  };
  return dlg('', null,
    h('h3', {}, '되살릴까요?'),
    h('p', {}, `지난번에 저장하지 않고 꺼진 작업이 있습니다${r.title ? `: ${r.title}` : ''}.`),
    h('div.row', {}, h('button.b.p', { onclick: () => done(true) }, '되살리기'), h('button.b', { onclick: () => done(false) }, '버리기')));
}

// 1분마다 임시 저장.
setInterval(async () => {
  if (!st.v || composing) return;
  await flushAll();
  if (st.v?.meta.dirty) call('autosave').catch(() => {});
}, 60000);

// 한글로 열어 둔 별표를 저장했는지 살핀다.
async function checkAnnex() {
  if (!st.v?.watching) return;
  try {
    const v = await call('annex_check');
    if (v.said.length) {
      st.v = v;
      render();
      toast(v.said.join(' · '));
    }
  } catch {
    // 다음에 다시 본다.
  }
}
setInterval(checkAnnex, 2500);
window.addEventListener('focus', checkAnnex);

export async function quitApp() {
  await flushAll();
  if (!st.v?.meta.dirty || (await askSave())) {
    await call('close').catch(() => {});
    quit();
  }
}
onCloseRequested(quitApp);

export function setCurLine(on) {
  st.curLine = on;
  keep('curLine', on);
  render();
}

export function setShowCur(on) {
  st.showCur = on;
  keep('showCur', on);
  render();
}

export { WORK_NAME };
refreshHome();

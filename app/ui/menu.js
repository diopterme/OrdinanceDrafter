// 창 맨 위 메뉴 줄(⑥ 1번): 파일ㆍ편집ㆍ보기ㆍ검토ㆍ도움말. 「설정」은 파일 메뉴 안.
import { h, dlg, keep } from './dom.js';
import { pick, call } from './bridge.js';
import { st, act, render, goHome, save, quitApp, setShowCur, setCurLine, toast, WORK_NAME } from './app.js';
import { editCmd, INSERTS, openFind, enterText, lineChoices } from './editor.js';
import { savePart } from './docs.js';
import { openCites } from './citeview.js';
import { openSimilar } from './similar.js';
import { stepFont } from './settings.js';
import { TOOLS, openTool } from './review.js';

// 항목: [이름, 할 일, 단축키, 꺼짐] | '-' | [이름, [하위 항목…]]
function menus() {
  const v = st.v;
  const m = v?.meta;
  const body = !!v && v.meta.work !== 'Repeal';
  const go = (place) => () => { st.place = place; render(); };
  const line = lineChoices();
  const amendName =m?.work === 'Enactment' ? '조례안' : m?.work === 'Repeal' ? '폐지조례안' : '개정문';
  return {
    파일: [
      ['처음 화면으로', goHome, '', !v],
      ['작업 열기…', openWork, 'Ctrl+O'],
      '-',
      ['저장', () => save(), 'Ctrl+S', !v],
      ['다른 이름으로 저장…', () => save(true), 'Ctrl+Shift+S', !v],
      '-',
      ['한글로 저장', [
        [amendName + '(부칙 포함)', () => savePart('amend'), '', !v],
        ['대비표', () => savePart('table'), '', !v?.table.available],
        ['고친 뒤 조례 전문', () => savePart('text'), '', !body],
      ]],
      ['서류 만들기…', go('docs'), '', !v],
      '-',
      ['설정…', () => { st.settingsOpen = true; render(); }],
      '-',
      ['끝내기', quitApp, 'Ctrl+Q'],
    ],
    편집: [
      ['되돌리기', () => act('undo'), 'Ctrl+Z', !m?.canUndo],
      ['다시', () => act('redo'), 'Ctrl+Y', !m?.canRedo],
      '-',
      ['찾기ㆍ바꾸기', openFind, 'Ctrl+F', !body],
      '-',
      ['넣기', INSERTS.map(([k, n]) => [n, () => editCmd('insert', { kind: k, shift: true }), '', !body])],
      ['지우기', () => editCmd('delete'), '', !body],
      ['되살리기', () => editCmd('restore'), '', !body],
      ['위로', () => editCmd('up'), 'Alt+↑', !body],
      ['아래로', () => editCmd('down'), 'Alt+↓', !body],
      ['위 단계', () => editCmd('promote'), 'Alt+←', !body],
      ['아래 단계', () => editCmd('demote'), 'Alt+→', !body],
      '-',
      ['개정문 쓰는 법', line.rewrite.map((x) => [check(x.on, x.name), x.todo])],
      [check(line.shift?.on, '뒤 번호 밀기'), () => line.shift.todo(), '', !line.shift],
      '-',
      ['글로 쓰기', () => { st.place = 'body'; enterText(); }, '', !body || !!st.textMode],
    ],
    보기: [
      [check(st.showCur, '현행 칸'), () => setShowCur(!st.showCur), '', !body],
      [check(st.curLine, '바뀐 줄 밑에 현행 글'), () => setCurLine(!st.curLine), '', !body || st.showCur],
      [check(st.tocOpen, '차례'), () => { st.tocOpen = !st.tocOpen; keep('tocOpen', st.tocOpen); render(); }, '', !v],
      '-',
      ['글 크게', () => stepFont(1), 'Ctrl+휠↑'],
      ['글 작게', () => stepFont(-1), 'Ctrl+휠↓'],
      '-',
      ['다른 시군 같은 조…', openSimilar, '', !body || st.sel == null],
      ['인용한 법령 조문…', openCites, '', !body || st.sel == null],
    ],
    검토: [
      ...Object.entries(TOOLS).map(([k, t]) => [t.name, () => openTool(k), '', !v || !!st.textMode || !!st.review?.busy]),
    ],
    도움말: [
      ['단축키 모음', keysDialog],
      ['의견 보내기…', aboutDialog],
      '-',
      ['이 프로그램은', aboutDialog],
    ],
  };
}

const check = (on, name) => (on ? '✓ ' : '　') + name;

async function openWork() {
  const p = await pick('open');
  if (p) act('open', { path: p });
}

// 열린 메뉴 이름과 펼친 하위 메뉴 이름.
const ui = { open: null, sub: null };

function close() {
  ui.open = null;
  ui.sub = null;
  document.removeEventListener('mousedown', outside);
}

function outside(e) {
  if (!e.target.closest('.menubar')) {
    close();
    render();
  }
}

function openMenu(name, focusFirst) {
  ui.open = name;
  ui.sub = null;
  document.addEventListener('mousedown', outside);
  render();
  if (focusFirst) document.querySelector('.mdrop .mi:not([disabled])')?.focus();
  else document.querySelector(`.mname[data-m="${name}"]`)?.focus();
}

function runItem(fn) {
  close();
  render();
  fn();
}

function item([name, todo, keys, off]) {
  if (Array.isArray(todo)) {
    const on = ui.sub === name;
    // 이미 펼친 하위 메뉴면 다시 그리지 않는다. 다시 그리면 마우스 밑 단추가 바뀌어 누른 것이 빠진다.
    return h('div.msubwrap', { onmouseenter: () => { if (ui.sub !== name) { ui.sub = name; render(); } } },
      h('button.mi', { type: 'button', 'aria-haspopup': 'true', 'aria-expanded': on, disabled: todo.every((x) => x[3]), onclick: () => { ui.sub = on ? null : name; render(); } }, h('span', {}, name), h('kbd', {}, '▸')),
      on ? h('div.mdrop.side', { role: 'menu' }, todo.map(item)) : null);
  }
  return h('button.mi', { type: 'button', role: 'menuitem', disabled: !!off, onclick: () => runItem(todo) }, h('span', {}, name), keys ? h('kbd', {}, keys) : null);
}

// 메뉴 안에서 화살표로 오간다.
function menuKeys(e) {
  const names = Object.keys(menus());
  const i = names.indexOf(ui.open);
  if (e.key === 'Escape') {
    const name = ui.open;
    close();
    render();
    document.querySelector(`.mname[data-m="${name}"]`)?.focus();
  } else if ((e.key === 'ArrowRight' || e.key === 'ArrowLeft') && i >= 0 && !e.target.closest('.side')) {
    openMenu(names[(i + (e.key === 'ArrowRight' ? 1 : -1) + names.length) % names.length], e.target.classList.contains('mi'));
  } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    const drop = e.target.closest('.mdrop') || document.querySelector('.menubar > .mdrop');
    if (!drop) return;
    const list = [...drop.querySelectorAll(':scope > .mi:not([disabled]), :scope > .msubwrap > .mi')];
    const j = list.indexOf(e.target);
    list[(j + (e.key === 'ArrowDown' ? 1 : -1) + list.length) % list.length]?.focus();
  } else return;
  e.preventDefault();
  e.stopPropagation();
}

export function focusMenu() {
  document.querySelector('.mname')?.focus();
}

export function menuBar() {
  const all = menus();
  const m = st.v?.meta;
  return h('div.menubar', { role: 'menubar', onkeydown: menuKeys },
    Object.keys(all).map((name) => h('button.mname' + (ui.open === name ? '.on' : ''), {
      type: 'button', 'data-m': name, 'aria-haspopup': 'true', 'aria-expanded': ui.open === name,
      onclick: () => (ui.open === name ? (close(), render()) : openMenu(name, false)),
      onmouseenter: () => { if (ui.open && ui.open !== name) openMenu(name, false); },
    }, name)),
    ui.open ? h('div.mdrop', { role: 'menu', style: { left: menuLeft(ui.open) } }, all[ui.open].map((x) => (x === '-' ? h('div.msep') : item(x)))) : null,
    m ? h('div.name', {},
      h('b', {}, m.title || m.lawName || '(이름 없음)'),
      h('span.wk', {}, WORK_NAME[m.work]),
      m.fileName ? h('span.fn', {}, m.fileName + (m.dirty ? ' ●' : '')) : h('span.fn', {}, '저장 안 함')) : null);
}

// 펼친 메뉴는 그 메뉴 이름 아래에 둔다.
function menuLeft(name) {
  const el = document.querySelector(`.mname[data-m="${name}"]`);
  return el ? el.offsetLeft + 'px' : '0px';
}

function dialog(title, ...kids) {
  const layer = document.getElementById('layer');
  const done = () => layer.replaceChildren();
  layer.replaceChildren(dlg('', done, h('h3', {}, title), kids,
    h('div.row', {}, h('button.b.p', { onclick: done }, '닫기'))));
  layer.querySelector('.dlg button.p')?.focus();
}

const KEYS = [
  ['메뉴 줄로 가기', 'F10'],
  ['저장 / 다른 이름으로 저장', 'Ctrl+S / Ctrl+Shift+S'],
  ['작업 열기', 'Ctrl+O'],
  ['되돌리기 / 다시', 'Ctrl+Z / Ctrl+Y'],
  ['찾기ㆍ바꾸기', 'Ctrl+F'],
  ['같은 단계 새 줄', 'Enter'],
  ['한 단계 내려 새 줄', 'Shift+Enter'],
  ['위로 / 아래로 옮기기', 'Alt+↑ / Alt+↓'],
  ['위 단계 / 아래 단계', 'Alt+← / Alt+→'],
  ['줄 고르기 (글 칸 밖에서)', '↑ / ↓'],
  ['고른 줄 글 칸으로', 'Enter'],
  ['글 칸에서 나오기', 'Esc'],
  ['차례ㆍ검토 목록으로 가기', 'Tab'],
  ['글 크게 / 작게', 'Ctrl+마우스 휠'],
  ['끝내기', 'Ctrl+Q'],
];

function keysDialog() {
  dialog('단축키 모음',
    h('p.say', {}, '맥에서는 Ctrl 대신 ⌘(Command)입니다.'),
    h('table.keys', {}, KEYS.map(([n, k]) => h('tr', {}, h('td', {}, n), h('td', {}, h('kbd', {}, k))))));
}

function aboutDialog() {
  const tell = (to) => call('feedback', { to }).catch(toast);
  dialog('이 프로그램은',
    h('p', {}, h('b', {}, '조례안 생성기'), ` ${st.version ?? ''} 시험판`),
    h('p.say', {}, '현행 조례를 불러와 고치면 입법예고 공고문ㆍ조례안ㆍ대비표ㆍ의안을 한글 파일로 만듭니다.'),
    h('p', {}, '아직 다듬는 중입니다. 안 되는 곳이나 있었으면 하는 기능이 있으면 알려 주세요.'),
    h('div.row', {},
      h('button.b', { type: 'button', onclick: () => tell('github') }, 'GitHub에 글 남기기'),
      h('button.b', { type: 'button', onclick: () => tell('mail') }, '메일 보내기')),
    h('p.say', {}, 'Diopterme ㆍ www.diopter.me'));
}

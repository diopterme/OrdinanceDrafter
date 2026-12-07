// 창 맨 위 메뉴 줄(⑥ 1번): 파일ㆍ편집ㆍ보기ㆍ검토ㆍ도움말. 「설정」은 파일 메뉴 안.
import { h, dlg, keep } from './dom.js';
import { pick } from './bridge.js';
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
      ['의견 보내기…', feedbackDialog],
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

const MAIL = 'diopterme@gmail.com';
const ISSUES = 'https://github.com/diopterme/OrdinanceDrafter/issues';

function aboutDialog() {
  dialog('이 프로그램은',
    h('div.about', {},
      h('img', { src: 'icon.svg', width: 72, height: 72, alt: '' }),
      h('div', {},
        h('p.aname', {}, '조례안 생성기'),
        h('p.say', {}, `판 ${st.version ?? ''} (시험판)`))),
    h('p', {}, '현행 조례를 고치면 입법예고 공고문ㆍ조례안ㆍ신구조문대비표ㆍ의안을 한글 파일로 만들어 주는 프로그램입니다.'),
    h('table.keys', {},
      h('tr', {}, h('td', {}, '만든 이'), h('td', {}, 'Diopterme')),
      h('tr', {}, h('td', {}, '홈페이지'), h('td', {}, 'www.diopter.me')),
      h('tr', {}, h('td', {}, '메일'), h('td', {}, MAIL)),
      h('tr', {}, h('td', {}, '소스 코드'), h('td', {}, 'github.com/diopterme/OrdinanceDrafter')),
      h('tr', {}, h('td', {}, '라이선스'), h('td', {}, 'MIT (무료로 쓰고 고치고 나눌 수 있습니다)')),
      h('tr', {}, h('td', {}, '맞춤법 교정기'), h('td', {}, 'dadeum-gec-base, CC BY-SA 4.0'))),
    h('p.say', {}, '© 2026 Diopterme'));
}

// 의견은 주소만 보여 주고 복사하게 한다(메일 프로그램ㆍ브라우저를 열지 않는다).
function feedbackDialog() {
  const line = (name, text) => {
    const box = h('input.addr', { value: text, readOnly: true, onfocus: (e) => e.target.select() });
    const copy = async () => {
      box.select();
      const ok = await navigator.clipboard?.writeText(text).then(() => true, () => false) || document.execCommand('copy');
      toast(ok ? `${name} 주소를 복사했습니다` : '복사하지 못했습니다. 주소를 골라 Ctrl+C로 복사하세요.');
    };
    return h('div.addrline', {}, h('span', {}, name), box, h('button.b', { type: 'button', onclick: copy }, '복사'));
  };
  dialog('의견 보내기',
    h('p', {}, '안 되는 곳이나 있었으면 하는 기능을 아래 두 곳 중 편한 곳으로 보내 주세요.'),
    line('메일', MAIL),
    line('GitHub', ISSUES),
    h('p.say', {}, `판 번호(${st.version ?? ''})와 Windowsㆍmac 중 무엇을 쓰는지 같이 적어 주시면 빨리 찾습니다.`));
}

// 본문 자리(① 3번, ② 전부): [현행 | 고치는 칸] | 결과.
import { h, btn, later, flushAll } from './dom.js';
import { st, act, render, grow, scrollToSel, toast } from './app.js';
import { renderResult } from './result.js';
import { reviewPane, reviewTools } from './review.js';
import { openSimilar } from './similar.js';
import { openCites } from './citeview.js';
import { call } from './bridge.js';

export const INSERTS = [
  ['Jo', '조'], ['Hang', '항'], ['Ho', '호'], ['Mok', '목'],
  ['Sub1', '1)'], ['Sub2', '가)'], ['Sub3', '(1)'], ['Sub4', '(가)'],
  ['Jang', '장'], ['Jeol', '절'], ['Gwan', '관'], ['Pyeon', '편'], ['Text', '번호 없는 글'],
];
const UNIT = { Jo: '조', Hang: '항', Ho: '호' };
const TAG = { new: '신설', del: '삭제', mod: '개정', move: '이동', modmove: '개정ㆍ이동' };
const PLACE = new Set(['Pyeon', 'Jang', 'Jeol', 'Gwan']);

// 칸마다 0.25초 모아서 보낸다.
function send(id, f, value) {
  later('ed' + id + f, () => act(f === 'title' ? 'set_title' : 'set_text', f === 'title' ? { id, title: value } : { id, text: value }), 250);
}
const flush = flushAll;

// 본문 덩어리 + 예전 부칙 덩어리.
const allBlocks = () => st.v.blocks.concat((st.v.oldAddenda || []).flatMap((a) => a.blocks));

function lineOf(id) {
  for (const b of allBlocks()) for (const l of b.lines) if (l.id === id) return l;
  return null;
}

export async function editCmd(cmd, extra = {}) {
  return run(cmd, extra);
}

async function run(cmd, extra = {}) {
  if (st.sel == null) return toast('먼저 고칠 줄을 누르세요');
  await flush();
  await act(cmd, { id: st.sel, ...extra });
  scrollToSel();
}

function fieldKeys(e, l) {
  if (e.isComposing) return;
  if (e.key === 'Enter' && !e.shiftKey && e.target.dataset.f === 'text') {
    e.preventDefault();
    run('insert', { kind: l.kind, shift: true });
  } else if (e.key === 'Enter' && e.shiftKey) {
    e.preventDefault();
    run('demote').then(() => (st.focus = st.sel));
  } else if (e.key === 'Tab' && e.shiftKey) {
    e.preventDefault();
    run('promote');
  } else if (e.key === 'Escape') {
    e.target.blur();
  }
}

// 고른 줄을 바꾸면 다시 그리며 칸이 새로 생긴다. 마우스를 누르는 중에 그리면 누른 자리가 아니라 칸 맨 앞에 커서가 가므로,
// 마우스를 뗀 뒤(커서 자리가 정해진 뒤) 그린다. 다시 그릴 때 그 자리를 지킨다(app.js render).
let mouseDown = false;
document.addEventListener('mousedown', () => (mouseDown = true), true);
document.addEventListener('mouseup', () => (mouseDown = false), true);
function selectLine(id) {
  const go = () => { if (st.sel !== id) { st.sel = id; render(); } };
  if (mouseDown) document.addEventListener('mouseup', () => setTimeout(go), { once: true });
  else go();
}

function field(l, f) {
  const common = {
    'data-id': l.id,
    'data-f': f,
    onfocus: () => selectLine(l.id),
    onkeydown: (e) => fieldKeys(e, l),
    onblur: () => flush(),
  };
  if (f === 'title') {
    const el = h('input.ti', { ...common, value: l.title || '', placeholder: '제목', oninput: (e) => {
      fit(e.target);
      const row = e.target.closest('.ln.merged');
      if (row) alignMerged(row);
      send(l.id, f, e.target.value);
    } });
    return el;
  }
  return h('textarea.tx', { ...common, rows: 1, value: l.text, placeholder: l.status === 'new' ? '새 글을 적으세요' : '', oninput: (e) => { grow(e.target); send(l.id, f, e.target.value); } });
}

// 제목 칸 너비를 글자에 맞춘다.
const ruler = document.createElement('canvas').getContext('2d');
export function fit(input) {
  const cs = getComputedStyle(input);
  ruler.font = `${cs.fontWeight} ${cs.fontSize} ${cs.fontFamily}`;
  const w = ruler.measureText(input.value || input.placeholder).width;
  input.style.width = Math.ceil(w + 8) + 'px';
}

// 조 머리 + 첫 항 줄: 항 글 칸을 ②항 글과 같은 왼쪽에 두고, 첫 줄만 조 머리 길이만큼 들여 쓴다.
export function alignMerged(row) {
  const head = row.querySelector(':scope > .head');
  const ta = row.querySelector(':scope > textarea');
  if (!head || !ta) return;
  const cs = getComputedStyle(row);
  const em = parseFloat(cs.fontSize);
  head.style.left = cs.paddingLeft;
  const gap = 0.25 * em;
  const lab = head.querySelector('.hanglab');
  const left = row.dataset.indent * 1.5 * em + (lab ? lab.getBoundingClientRect().width + gap : 0);
  ta.style.marginLeft = left + 'px';
  ta.style.width = `calc(100% - ${left}px)`;
  // .head는 줄 끝까지 펼쳐 두었으므로 조 머리 길이는 마지막 조각의 오른쪽 끝으로 잰다.
  const headW = head.lastElementChild.getBoundingClientRect().right - head.getBoundingClientRect().left;
  ta.style.textIndent = Math.max(0, headW + gap - left) + 'px';
  grow(ta);
}

function spans(list, mark) {
  return list.map((s, i) => [i ? ' ' : '', s.x ? h(mark, {}, s.t) : s.t]);
}

// 한 줄(조는 첫 항과 한 줄).
function editLine(l, merged) {
  const cls = ['ln', 'k-' + l.kind, 'st-' + l.status];
  if (l.id === st.sel || merged?.id === st.sel) cls.push('sel');
  if (st.find?.q && (l.text.includes(st.find.q) || (l.title || '').includes(st.find.q) || merged?.text.includes(st.find.q))) cls.push('hit');
  // 현행 줄을 껐으면 마우스를 올릴 때 풍선으로(② 2번 사용자 추가).
  const balloon = !st.showCur && !st.curLine ? [l, merged].filter((x) => x?.was).map((x) => '현행: ' + x.was.cur.map((s) => s.t).join(' ')).join('\n') : '';
  const row = h('div.' + cls.join('.'), { title: balloon || null, 'data-id': l.id, style: { paddingLeft: l.depth * 1.5 + 'em' }, onmousedown: (e) => { if (!e.target.dataset.f && st.sel !== l.id) { st.sel = l.id; render(); } } });
  row.append(l.label ? h('span.lab', {}, l.label) : '');
  if (l.deleted) {
    row.append(h('span.gone', {}, '삭제'));
    return [row];
  }
  if (merged) {
    // 조 머리 뒤에 첫 항을 붙인 줄: 항 글의 둘째 줄부터는 ②항처럼 왼쪽에서 시작한다(alignMerged).
    row.classList.add('merged');
    row.dataset.indent = merged.depth - l.depth;
    const head = h('span.head', {}, row.firstChild, h('span.par', {}, '('), field(l, 'title'), h('span.par', {}, ')'), merged.label ? h('span.lab.hanglab', {}, merged.label) : null);
    row.append(head, field(merged, 'text'));
  } else if (l.kind === 'Jo') row.append(h('span.par', {}, '('), field(l, 'title'), h('span.par', {}, ')'));
  else if (PLACE.has(l.kind)) row.append(field(l, 'title'));
  else row.append(field(l, 'text'));
  const out = [row];
  for (const x of [l, merged]) {
    if (x?.was && !st.showCur && st.curLine) out.push(h('div.was', { style: { paddingLeft: x.depth * 1.5 + 'em' } }, '현행: ', x.was.title != null ? ['(', h('del', {}, x.was.title || '제목 없음'), ') '] : '', spans(x.was.cur, 'del')));
  }
  return out;
}

function pairUp(lines) {
  const out = [];
  for (let i = 0; i < lines.length; i++) {
    const l = lines[i];
    const next = lines[i + 1];
    if (l.kind === 'Jo' && !l.deleted && next && next.kind === 'Hang' && next.depth === l.depth + 1) {
      out.push([l, next]);
      i++;
    } else out.push([l, null]);
  }
  return out;
}

function curLines(b) {
  if (!b.cur.length) return h('div.cur.none', {}, b.lines[0]?.status === 'new' ? '(새로 넣은 칸)' : '');
  const was = new Map(b.lines.filter((l) => l.was).map((l) => [l.id, l.was]));
  const rows = pairUp(b.cur);
  return h('div.cur', {}, rows.map(([c, m]) =>
    h('div.cl', { style: { paddingLeft: c.depth * 1.5 + 'em' } },
      c.label ? h('span.lab', {}, c.label) : '',
      c.kind === 'Jo' ? `(${c.title || ''}) ` : PLACE.has(c.kind) ? (c.title || '') + ' ' : '',
      m ? [m.label ? h('span.lab', {}, m.label) : '', curText(m, was)] : curText(c, was))));
}

function curText(c, was) {
  if (c.deleted) return '삭제';
  const w = was.get(c.id);
  return w ? spans(w.cur, 'del') : c.text;
}

// 기호 넣기: 법제처 책이 정한 것(「」 기준 744쪽, “” 길라잡이 418쪽, ㆍ 정비기준 112쪽)과 견본 서류에 쓰인 것.
// 가운뎃점은 「ㆍ」 한 가지로만 넣는다(견본에는 여섯 가지 글자가 섞여 있어 찾기ㆍ검사에서 다른 글자가 된다).
const PAIRS = [['「」', '낫표: 법령 이름 인용'], ['“”', '큰따옴표: 개정문에서 고칠 글자 인용'], ['‘’', '작은따옴표']];
const SINGLES = [['ㆍ', '가운뎃점: 대등한 말 잇기'], ['○', '동그라미'], ['∼', '물결표: 기간ㆍ범위'], ['※', '참고 표']];
const CIRCLED = Array.from({ length: 20 }, (_, i) => String.fromCharCode(0x2460 + i));

// 글 칸의 커서 자리에 넣는다. 짝 기호는 고른 글을 감싸고, 고른 글이 없으면 커서를 가운데 둔다.
function putSymbol(sym, pair) {
  const el = document.activeElement;
  if (!el || !el.dataset || !el.dataset.f || el.selectionStart == null) return toast('먼저 글 칸을 누르세요');
  const [s, e] = [el.selectionStart, el.selectionEnd];
  el.setRangeText(pair ? sym[0] + el.value.slice(s, e) + sym[1] : sym, s, e, 'end');
  if (pair && s === e) el.setSelectionRange(s + 1, s + 1);
  el.dispatchEvent(new Event('input', { bubbles: true }));
}

// 누를 때 글 칸에서 커서가 빠지지 않게 mousedown을 막는다.
const keepFocus = (e) => e.preventDefault();

function symbolGroup() {
  const b = (sym, title, pair) => h('button.b.sym', { type: 'button', title, onmousedown: keepFocus, onclick: () => putSymbol(sym, pair) }, pair ? sym[0] + ' ' + sym[1] : sym);
  const circled = h('select.ins', { title: '항 번호 기호', onchange: (e) => {
    const c = e.target.value;
    e.target.value = '';
    if (c) putBack(c);
  } }, h('option', { value: '' }, '①▾'), CIRCLED.map((c) => h('option', { value: c }, c)));
  return h('div.grp', {}, PAIRS.map(([s, t]) => b(s, t, true)), SINGLES.map(([s, t]) => b(s, t, false)), circled, h('small', {}, '기호'));
}

// 고르기 상자는 누르면 글 칸에서 커서가 빠진다. 빠지기 전 칸과 자리를 기억해 두었다가 거기에 넣는다.
let lastField = null;
document.addEventListener('focusout', (e) => {
  const el = e.target;
  if (el && el.dataset && el.dataset.f) lastField = { id: el.dataset.id, f: el.dataset.f, s: el.selectionStart, e: el.selectionEnd, value: el.value };
});
function putBack(sym) {
  const f = lastField;
  const el = f && document.querySelector(`[data-id="${f.id}"][data-f="${f.f}"]`);
  // 그 사이 글이 바뀌었으면 기억한 자리가 맞지 않는다.
  if (!el || el.value !== f.value) return toast('먼저 글 칸을 누르세요');
  el.focus();
  el.setSelectionRange(f.s, f.e);
  putSymbol(sym, false);
}

// 맨 위 단추 줄. 탭 둘 「작성 | 검토」(⑥ 2번). 늘 같은 자리에 있어 줄을 눌러도 글이 밀리지 않는다.
export function toolbar(v) {
  const tab = (k, n, off) => h('button.tab' + (st.mode === k ? '.on' : ''), { type: 'button', disabled: off, 'aria-pressed': st.mode === k, onclick: () => { st.mode = k; render(); } }, n);
  const tabs = h('div.grp.modes', {}, tab('write', '작성'), tab('review', '검토', !!st.textMode));
  if (st.mode === 'review') return h('div.toolbar', {}, tabs, reviewTools());
  if (v.meta.work === 'Repeal' || st.textMode || st.settings?.buttons === 'menu') return h('div.toolbar', {}, tabs);
  return h('div.toolbar', {}, tabs, writeTools());
}

function writeTools() {
  const l = lineOf(st.sel);
  const menu = h('select.ins', { disabled: !l, title: '고른 줄 기준으로 넣습니다. Enter: 같은 단계 새 줄', onchange: (e) => { const k = e.target.value; e.target.value = ''; if (k) run('insert', { kind: k, shift: true }); } },
    h('option', { value: '' }, '＋ 넣기 ▾'), INSERTS.map(([k, n]) => h('option', { value: k }, n)));
  return [
    h('div.grp', {}, menu,
      btn('x', '지우기', () => run('delete'), { disabled: !l || l.deleted }),
      btn('back', '되살리기', () => run('restore'), { title: '현행으로 되돌리기', disabled: !l || l.status === 'new' || l.status === 'same' }),
      btn('up', '위로', () => run('up'), { title: 'Alt+↑', disabled: !l }),
      btn('down', '아래로', () => run('down'), { title: 'Alt+↓', disabled: !l }),
      btn('left', '위 단계', () => run('promote'), { title: '한 단계 올리기 (Shift+Tab · Alt+←)', disabled: !l }),
      btn('right', '아래 단계', () => run('demote'), { title: '한 단계 내리기 (Shift+Enter · Alt+→)', disabled: !l }),
      h('small', {}, '고치기')),
    symbolGroup(),
    h('div.grp', {}, btn('search', '다른 시군', openSimilar, { title: '고른 줄의 조를 다른 시군은 어떻게 썼나 보기', disabled: !l }), h('small', {}, '보기'))];
}

// 고른 줄에만 쓰는 고르기(개정문 쓰는 법, 뒤 번호 밀기). 오른쪽 단추 메뉴와 「편집」 메뉴에 둔다.
export function lineChoices() {
  const l = st.v && st.sel != null ? lineOf(st.sel) : null;
  const rewrite = l?.canRewrite
    ? [['Auto', '자동'], ['Words', '글자만 바꿈'], ['Full', `${UNIT[l.kind]} 전체를 새로`]].map(([m, n]) => ({ name: n, on: l.rewrite === m, todo: () => run('rewrite', { mode: m }) }))
    : [];
  const shift = l?.canShift ? { on: l.shift, todo: () => run('shift', { on: !l.shift }) } : null;
  return { rewrite, shift };
}

// 마우스 오른쪽 단추 메뉴(② 4번 사용자 추가). 단추 줄일 때도 쓸 수 있다.
function contextMenu(e, b) {
  const ln = e.target.closest('.ln');
  if (!ln) return;
  e.preventDefault();
  // 다른 칸에 커서가 있으면 다시 그릴 때 그 칸이 커서를 되찾아 고른 줄이 앞 칸으로 돌아간다.
  document.activeElement?.blur();
  // 조와 첫 항이 한 줄이면 누른 글 칸의 줄(항)을 고른다.
  st.sel = +(e.target.closest('[data-f]')?.dataset.id ?? ln.dataset.id);
  render();
  const l = lineOf(st.sel);
  if (!l) return;
  const close = () => document.getElementById('cmenu')?.remove();
  close();
  const { rewrite, shift } = lineChoices();
  const item = (name, cmd, extra, off) => h('button.mi', { type: 'button', disabled: off, onclick: () => { close(); run(cmd, extra); } }, name);
  const m = h('div', { id: 'cmenu', class: 'cmenu', style: { left: e.clientX + 'px', top: e.clientY + 'px' } },
    h('div.mh', {}, whoName(b, l)),
    h('div.msub', {}, '넣기: ', INSERTS.slice(0, 8).map(([k, n]) => h('button.mk', { type: 'button', onclick: () => { close(); run('insert', { kind: k, shift: true }); } }, n))),
    item('지우기', 'delete', {}, l.deleted),
    item('되살리기', 'restore', {}, l.status === 'new' || l.status === 'same'),
    item('위로', 'up'), item('아래로', 'down'),
    item('위 단계로', 'promote'), item('아래 단계로', 'demote'),
    rewrite.length ? h('div.msub', {}, '개정문: ', rewrite.map((x) => h('button.mk' + (x.on ? '.on' : ''), { type: 'button', onclick: () => { close(); x.todo(); } }, x.name))) : null,
    shift ? h('button.mi', { type: 'button', title: '가지번호(제3조의2) 대신 뒤 조ㆍ호 번호를 하나씩 밉니다', onclick: () => { close(); shift.todo(); } }, (shift.on ? '✓ ' : '') + '뒤 번호 밀기') : null,
    h('button.mi', { type: 'button', onclick: () => { close(); openSimilar(); } }, '다른 시군 같은 조 보기…'),
    h('button.mi', { type: 'button', onclick: () => { close(); openCites(); } }, '인용한 법령 조문 보기…'));
  document.body.append(m);
  const r = m.getBoundingClientRect();
  if (r.bottom > innerHeight) m.style.top = Math.max(4, innerHeight - r.height - 4) + 'px';
  if (r.right > innerWidth) m.style.left = Math.max(4, innerWidth - r.width - 4) + 'px';
  setTimeout(() => document.addEventListener('mousedown', function off(ev) { if (!m.contains(ev.target)) { close(); document.removeEventListener('mousedown', off); } }), 0);
}

function whoName(b, l) {
  const head = b.lines[0];
  const jo = head.label + (head.title ? `(${head.title})` : '');
  return l.id === head.id ? jo : `${jo} ${l.label || '번호 없는 줄'}`;
}

function blockTag(b) {
  const s = b.lines[0].status;
  if (s !== 'same') return s;
  return b.changed ? 'mod' : 'same';
}

function editBlock(b) {
  const tag = blockTag(b);
  const sel = b.lines.some((l) => l.id === st.sel);
  const el = h('div.blk.b-' + tag + (sel ? '.sel' : ''), { 'data-block': b.id, oncontextmenu: (e) => contextMenu(e, b) },
    tag !== 'same' ? h('span.tag.t-' + tag, {}, TAG[tag]) : null,
    pairUp(b.lines).map(([l, m]) => editLine(l, m)));
  return el;
}

function repealView(v) {
  return h('div.place.repeal', {},
    h('h2', {}, '폐지'),
    h('p.say', {}, '조례 전체를 폐지합니다. 고칠 조문은 없고, 서류에는 폐지조례안과 현행 조례 전문이 들어갑니다.'),
    h('div.pane.cur-all', {}, v.repealed.map((b) => curLines({ ...b, kind: 'Jo', lines: [] }))));
}

// 글 모드: 개정안 본문을 글 한 판으로 고치거나 다른 한글 파일에서 붙여 넣는다. 칸으로 돌아갈 때 원래 칸에 맞춘다.
export async function enterText() {
  await flush();
  st.mode = 'write';
  try {
    const r = await call('text_get');
    st.textMode = { text: r.text };
    render();
    document.querySelector('[data-id="textmode"]')?.focus();
  } catch (e) {
    toast(e);
  }
}

async function leaveText(force = false) {
  const v = await act('text_apply', { text: st.textMode.text, force });
  if (!v) return; // 못 읽었으면 글 모드에 남는다.
  if (v.numbers) {
    // 번호가 이상하면 글 모드에 남아 고칠 곳을 보여 준다.
    st.textMode.numbers = v.numbers;
    render();
    return;
  }
  st.textMode = null;
  render();
  if (v.said) toast(v.said.join(' '));
}

function textPane() {
  return h('div.textmode', {},
    h('p.say', {}, '다른 한글 파일에서 고친 조문을 통째로 붙여 넣어도 됩니다. 「칸으로 돌아가기」를 누르면 빈칸ㆍ따옴표ㆍ가운뎃점 모양을 현행에 맞추고, 조마다 내용으로 원래 칸을 찾아 맞춥니다. 조례 이름 줄과 부칙은 빼고 읽습니다.'),
    st.textMode.numbers ? numberProblems(st.textMode.numbers) : null,
    h('textarea.tm', { 'data-id': 'textmode', 'data-f': 'text', spellcheck: false, value: st.textMode.text, oninput: (e) => (st.textMode.text = e.target.value) }));
}

function numberProblems(list) {
  return h('div.numwarn', { role: 'alert' },
    h('b', {}, '적은 번호를 확인해 주세요'),
    h('ul', {}, list.map((m) => h('li', {}, m))),
    h('p', {}, '글에서 번호를 고친 뒤 다시 「칸으로 돌아가기」를 누르세요. 적은 번호를 버리고 프로그램이 차례대로 다시 매기게 하려면 「번호 다시 매겨 넣기」를 누르세요.'),
    h('button.b.small', { onclick: () => leaveText(true) }, '번호 다시 매겨 넣기'));
}

function textButtons(canText) {
  if (st.textMode) {
    return [
      h('button.b.small.p.push', { onclick: () => leaveText(), title: '글을 칸으로 나눠 원래 칸에 맞춥니다' }, '칸으로 돌아가기'),
      h('button.b.small', { onclick: () => { if (confirm('글에서 고친 것을 버리고 칸으로 돌아갈까요?')) { st.textMode = null; render(); } } }, '그만두기'),
    ];
  }
  return canText ? h('button.b.small', { onclick: enterText, title: '개정안 본문을 글 한 판으로 고칩니다' }, '글로 쓰기') : null;
}

// 예전 부칙(일부개정). 고치면 개정문에 「부칙 제2조 중 …」과 대비표가 들어간다(기준 767쪽).
function oldAddenda(v, withCur) {
  const list = v.oldAddenda || [];
  if (!list.length) return null;
  const changed = list.filter((a) => a.blocks.some((b) => b.changed || b.lines[0].status !== 'same'));
  const open = st.adOpen ?? changed.length > 0;
  return h('div.oldad', {},
    h('button.b.small.adtoggle', { onclick: () => { st.adOpen = !open; render(); } },
      `${open ? '▾' : '▸'} 예전 부칙 ${list.length}개` + (changed.length ? ` · 고친 부칙 ${changed.length}개` : '')),
    open ? [
      h('p.say', {}, '유효기간을 늘리는 것처럼 예전 부칙을 고치면 개정문에 「부칙 제2조 중 “…”을 “…”로 한다.」 문장과 대비표가 저절로 들어갑니다.'),
      list.map((a) => h('div.ad', {},
        h('div.adhead', {}, a.head),
        changed.includes(a) ? labelEditor(a) : null,
        a.blocks.map((b) => h('div.brow' + (withCur ? '' : '.solo'), {}, withCur ? curLines(b) : null, editBlock(b))))),
    ] : null);
}

// 개정문에서 이 부칙을 부르는 말. 다른 조례가 고친 부칙이거나 그때 조례 이름이 달랐으면 사람이 고친다.
function labelEditor(a) {
  return h('label.adlabel', {},
    '개정문에서 부르는 말 ',
    h('input.ti', { 'data-id': 'adl' + a.id, 'data-f': 'label', value: a.label ?? a.auto, placeholder: a.auto,
      oninput: (e) => later('adl' + a.id, () => act('addendum_label', { id: a.id, label: e.target.value === a.auto ? '' : e.target.value }), 250) }),
    h('span.say', {}, '다른 조례가 고친 부칙이거나 그때 조례 이름이 달랐으면 고치세요.'));
}

function editPane(v, withCur) {
  const rows = v.blocks.map((b) =>
    h('div.brow' + (withCur ? '' : '.solo'), {}, withCur ? curLines(b) : null, editBlock(b)));
  // 일부개정에서 이름을 바꾸면 개정문에 「제명 “…”을 “…”로 한다.」가 들어간다.
  const title = v.meta.work === 'Enactment' || v.meta.work === 'Partial'
    ? h('div.lawtitle', {}, '조례 이름 ', h('input.ti.big', { 'data-id': 'law', 'data-f': 'law', value: v.meta.title, oninput: (e) => later('lawtitle', () => act('set_law_title', { title: e.target.value }), 250) }))
    : null;
  return h('div.pane.edit', {},
    h('div.ph', {},
      withCur ? h('span.pc', {}, '현행') : null,
      h('span.pc.main', {}, '고치는 칸'),
      textButtons(v.blocks.length > 0 || v.meta.work !== 'Enactment')),
    st.find ? findBar(v) : null,
    h('div.edit-scroll', {}, title, rows, oldAddenda(v, withCur), h('div.endpad', {},
      v.blocks.length ? '' : btn('plus', '첫 조 넣기', () => act('insert_first')))));
}

// 검토 탭은 현행 칸 자리에 검토 목록을 두고 결과 칸을 끈다(⑥ 2번).
export function renderBody(v) {
  const review = st.mode === 'review' && !st.textMode;
  if (v.meta.work === 'Repeal') return review ? h('div.bodyplace.review', {}, reviewPane(), repealView(v)) : h('div.bodyplace.one', {}, repealView(v), renderResult(v));
  if (st.textMode) {
    return h('div.bodyplace.nocur', {},
      h('div.pane.edit', {}, h('div.ph', {}, h('span.pc.main', {}, '고치는 글'), textButtons(true)), textPane()),
      renderResult(v));
  }
  if (review) return h('div.bodyplace.review', {}, reviewPane(), editPane(v, false));
  const withCur = st.showCur && (v.meta.work === 'Partial' || v.meta.work === 'Full');
  return h('div.bodyplace' + (withCur ? '' : '.nocur'), {}, editPane(v, withCur), renderResult(v));
}

export function openFind() {
  if (!st.v || st.v.meta.work === 'Repeal') return;
  st.place = 'body';
  st.find = st.find || { q: '', r: '', bulk: true, at: -1 };
  render();
  document.querySelector('.findbar input')?.focus();
}

// Ctrl+F 찾기ㆍ바꾸기(② 7번).
function findBar(v) {
  const f = st.find;
  const hits = [];
  for (const b of v.blocks) for (const l of b.lines) if (f.q && (l.text.includes(f.q) || (l.title || '').includes(f.q))) hits.push(l.id);
  const go = (d) => {
    if (!hits.length) return;
    f.at = (f.at + d + hits.length) % hits.length;
    st.sel = hits[f.at];
    render();
    scrollToSel();
  };
  const q = h('input', { 'data-id': 'find', 'data-f': 'q', placeholder: '찾을 말', value: f.q, oninput: (e) => { f.q = e.target.value; f.at = -1; render(); }, onkeydown: (e) => { if (e.key === 'Enter') go(e.shiftKey ? -1 : 1); if (e.key === 'Escape') { st.find = null; render(); } } });
  const r = h('input', { 'data-id': 'find', 'data-f': 'r', placeholder: '바꿀 말', value: f.r, oninput: (e) => (f.r = e.target.value) });
  return h('div.findbar', {}, q, h('button.b.small', { onclick: () => go(-1), title: 'Shift+Enter' }, '◀'), h('button.b.small', { onclick: () => go(1), title: 'Enter' }, '▶'),
    h('span.cnt', {}, f.q ? `${hits.length}곳` : ''), r,
    h('button.b.small.p', { disabled: !f.q || !hits.length, onclick: async () => { const v2 = await act('replace_all', { from: f.q, to: f.r, bulk: f.bulk }); if (v2?.said) toast(v2.said.join(' ')); } }, '모두 바꾸기'),
    h('label.opt', { title: '여러 조에 걸친 같은 말 바꾸기를 개정문 한 문장으로 씁니다' }, h('input', { type: 'checkbox', checked: f.bulk, onchange: (e) => (f.bulk = e.target.checked) }), '개정문을 한 문장으로 모으기(일괄 변경)'),
    h('button.b.small', { onclick: () => { st.find = null; render(); } }, '닫기'));
}

// 칸 선택 중(글 칸 밖)일 때의 키. backend-design.md 6.3.
export function keyNav(e) {
  const a = document.activeElement;
  if (a && (a.tagName === 'INPUT' || a.tagName === 'TEXTAREA' || a.tagName === 'SELECT')) return;
  const ids = [...document.querySelectorAll('.blk .ln')].map((x) => +x.dataset.id);
  if (!ids.length) return;
  const i = ids.indexOf(st.sel);
  if (e.altKey && e.key === 'ArrowUp') run('up');
  else if (e.altKey && e.key === 'ArrowDown') run('down');
  else if (e.altKey && e.key === 'ArrowLeft') run('promote');
  else if (e.altKey && e.key === 'ArrowRight') run('demote');
  else if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
    const j = Math.max(0, Math.min(ids.length - 1, i < 0 ? 0 : i + (e.key === 'ArrowUp' ? -1 : 1)));
    st.sel = ids[j];
    render();
    scrollToSel();
  } else if (e.key === 'Enter' && st.sel != null) {
    st.focus = st.sel;
    render();
  } else return;
  e.preventDefault();
}

// 검토 탭(⑥ 2~6, 9번, docs/review-redesign.md): 법령안편집기처럼 위 단추 줄에 검사 단추가 따로 있고,
// 누른 검사의 결과 표만 왼쪽 칸(현행 칸 자리)에 보인다. 고치지 않은 것은 표에 남고, 맞는지는 사람이 보고 정한다(⑥ 5번).
import { h, dlg, press, flushAll, load, keep } from './dom.js';
import { st, act, render, scrollToSel, toast } from './app.js';
import { call } from './bridge.js';

// 검사 항목 이름(표의 「검사 항목」ㆍ「오류 유형」ㆍ「서류」 칸).
const KIND = {
  empty: '빈 곳',
  order: '번호ㆍ차례',
  refs: '가리키는 조',
  spacing: '띄어쓰기ㆍ괄호',
  abbr: '줄임말ㆍ한자',
  cite: '인용 법령',
  amend: '개정문',
  addenda: '부칙',
  annex: '별표ㆍ서식',
};

// 단추 줄의 검사 단추. kinds: 이 컴퓨터 안 검사 결과(`review`)에서 가져올 것. head: 표의 둘째 칸 이름.
export const TOOLS = {
  form: { name: '형식 검사', kinds: ['empty', 'order', 'refs'], head: '오류 유형' },
  article: { name: '조문 검사', kinds: ['spacing', 'abbr'], head: '검사 항목' },
  term: { name: '용어 검사', kinds: ['ease'], words: ['바꿀 말', '추천 말'] },
  spell: { name: '맞춤법 검사', kinds: [], words: ['틀린 말', '고칠 말'] },
  papers: { name: '서류 검사', kinds: ['amend', 'addenda', 'annex'], head: '서류' },
  citedby: { name: '인용한 자치법규', kinds: [] },
};

// 조문 검사의 검사 항목(이 컴퓨터에 기억). 처음에는 모두 켜짐.
const ARTICLE = ['spacing', 'abbr', 'cite'];
const articleOn = new Set(load('articleChecks', ARTICLE));

// 하나씩 묻는 검사(진행 막대ㆍ「중지」). 끝까지 보면 true.
async function pass(r, label, list, ask) {
  r.step = { label, done: 0, total: list.length };
  for (const x of list) {
    render();
    if (st.review !== r || r.stop) return false;
    const got = await ask(x);
    if (st.review !== r) return false;
    if (got.offline) {
      r.offline = true;
      return false;
    }
    r.items.push(...got.items);
    r.step.done++;
  }
  return true;
}

// 이 컴퓨터 안에서 하는 검사 가운데 이 단추 것만.
async function localItems(tool) {
  const kinds = TOOLS[tool].kinds.filter((k) => tool !== 'article' || articleOn.has(k));
  if (!kinds.length) return [];
  const all = (await call('review')).items;
  // 검사 항목 차례대로.
  return kinds.flatMap((k) => all.filter((x) => x.kind === k));
}

async function steps(r) {
  r.items = await localItems(r.tool);
  if (r.tool === 'article' && articleOn.has('cite')) {
    await pass(r, '인용 법령', (await call('cite_laws')).laws, (law) => call('cite_law', { law }));
  } else if (r.tool === 'spell') {
    const sp = await call('spell_ids');
    if (sp.installed) await pass(r, '맞춤법', sp.ids, (id) => call('spell_one', { id }));
  } else if (r.tool === 'citedby') {
    const c = await call('cited_list');
    if (c.offline) r.offline = true;
    else await pass(r, '인용한 자치법규', c.list, (x) => call('cited_one', { seq: x.seq }));
  }
}

async function run(tool) {
  await flushAll();
  const r = { tool, items: [], busy: true, sel: 0, pick: 0 };
  st.review = r;
  render();
  try {
    await steps(r);
  } catch (e) {
    toast(e);
  }
  r.busy = false;
  if (st.review === r) render();
}

// 검사 단추를 누름. 맞춤법은 검사기가 없으면 받을지 먼저 묻는다.
export async function openTool(tool) {
  st.place = 'body';
  st.mode = 'review';
  if (st.review?.busy) return render();
  if (tool === 'spell' && !st.spell) {
    try {
      st.spell = await call('spell_status');
    } catch (e) {
      return toast(e);
    }
  }
  if (tool !== 'spell' || st.spell?.installed) return run(tool);
  // 받는 중이면 다 받은 뒤 검사한다. 안 받았으면 묻고, 답한 뒤에 칸을 바꾼다.
  if (st.spell?.running) {
    st.review = { tool, items: [], waiting: true };
    return render();
  }
  render();
  askSpell();
}

// 바꾼 뒤: 이 컴퓨터 안 검사는 다시 하고, 맞춤법은 바꾼 칸만 다시 본다. 인터넷으로 본 것은 바꾼 줄만 뺀다.
async function refresh(r, x, ids) {
  const kept = r.items.filter((y) => y !== x && !TOOLS[r.tool].kinds.includes(y.kind));
  let items = [...(await localItems(r.tool)), ...kept];
  if (r.tool === 'spell') {
    for (const id of ids) items = [...items.filter((y) => y.id !== id), ...(await call('spell_one', { id })).items];
  }
  r.items = items;
  r.sel = Math.min(r.sel, Math.max(0, items.length - 1));
  r.pick = 0;
}

async function fix(x, f) {
  const v = f.ids
    ? await act('fix_many', { ids: f.ids, found: f.found, to: f.to })
    : await act('ease_fix', { id: x.id, start: f.start, found: f.found, to: f.to, exact: f.exact });
  const r = st.review;
  if (!v || !r) return false;
  try {
    await refresh(r, x, f.ids || [x.id]);
  } catch (e) {
    toast(e);
  }
  render();
  return true;
}

// 고칠 말이 정해진 줄의 바꿀 것.
function fixOf(x) {
  if (x.kind === 'ease') return { start: x.start, found: x.found, to: x.to[0], exact: false };
  if (x.kind === 'spell') return { start: x.start, found: x.found, to: x.to, exact: true };
  return x.fix ? { ...x.fix, exact: true } : null;
}

// 표에 보일 고칠 말. 두 칸 빈칸은 고칠 말(「의 기」)만 보면 무엇을 바꾸는지 모른다.
function fixWord(f) {
  return f.found.replace(/ {2,}/g, ' ') === f.to ? '빈칸 한 칸으로' : f.to;
}

// 줄을 고르면 그 자리로 간다.
function choose(r, i) {
  const x = r.items[i];
  r.sel = i;
  r.pick = 0;
  if (x?.id) {
    st.sel = x.id;
    st.focus = x.id;
  } else if (x?.place) {
    st.place = x.place;
  }
  render();
  if (x?.id) scrollToSel();
}

const choices = (x) => (x.kind === 'ease' ? x.to : [x.to]);

// 「…앞글 [말] 뒷글…」
function inText(x, word) {
  const sp = x.found.match(/^\s*/)[0];
  const tail = x.found.match(/\s*$/)[0];
  const w = word.trim();
  return ['…', x.pre, sp, h('mark', {}, w), w ? tail : '', x.post, '…'];
}

// 용어ㆍ맞춤법: 고른 줄의 추천 말을 문장째 보이고 바꾼다(법령안편집기 「용어 검사」).
function picker(r) {
  const x = r.items[r.sel];
  if (!x) return null;
  const list = choices(x);
  const name = `pick-${r.sel}`;
  return h('div.rvpick', {},
    h('div.rvrow', {}, h('span.rvk', {}, TOOLS[r.tool].words[0]), h('span', {}, inText(x, x.found))),
    h('div.rvrow', {}, h('span.rvk', {}, TOOLS[r.tool].words[1]),
      h('div', {}, list.map((t, i) => h('label.rvc', {},
        h('input', { type: 'radio', name, checked: r.pick === i, onchange: () => { r.pick = i; render(); } }),
        h('span', {}, inText(x, t)))))),
    x.help ? h('div.rvrow', {}, h('span.rvk', {}, '도움말'), h('p.eh', {}, x.help)) : null,
    h('div.rvbtns', {},
      h('button.b.p', { type: 'button', onclick: () => fix(x, { ...fixOf(x), to: list[r.pick] }) }, '바꾸기'),
      h('button.b', { type: 'button', onclick: () => fixAll(r, x, list[r.pick]) }, '모두 바꾸기'),
      h('button.b', { type: 'button', disabled: r.sel >= r.items.length - 1, onclick: () => choose(r, r.sel + 1) }, '다음')));
}

// 같은 말을 같은 추천 말로 모두. 하나 바꿀 때마다 자리가 밀리므로 다시 검사한 표에서 다음 것을 찾는다.
async function fixAll(r, x, to) {
  const same = (y) => y.found.trim() === x.found.trim() && choices(y).includes(to);
  let n = 0;
  for (let y = x; y; y = r.items.find(same)) {
    const before = r.items.length;
    if (!(await fix(y, { ...fixOf(y), to }))) break;
    n++;
    // 바꾼 말이 또 걸리면 끝이 없다.
    if (r.items.length >= before) break;
  }
  toast(`${n}곳을 바꿨습니다`);
}

function cols(r) {
  const t = TOOLS[r.tool];
  if (t.words) return ['번호', '조문', ...t.words];
  if (r.tool === 'citedby') return ['번호', '내용'];
  if (r.tool === 'papers') return ['번호', t.head, '내용'];
  return ['번호', t.head, '조문', '내용', '고칠 말', ''];
}

// 내용 글에서 고칠 말과 다른 낱말을 빨갛게. 빈칸만 다르면 칠할 글자가 없어 그 앞뒤 낱말까지 넓힌다.
function marked(text, f) {
  const found = f?.found?.trim();
  const at = found ? text.indexOf(found) : -1;
  if (at < 0) return text;
  const to = f.to.trim();
  let a = 0;
  while (a < found.length && a < to.length && found[a] === to[a]) a++;
  let b = found.length;
  let c = to.length;
  while (b > a && c > a && found[b - 1] === to[c - 1]) { b--; c--; }
  const edge = /[\s「」()]/;
  while (a > 0 && !edge.test(found[a - 1])) a--;
  while (b < found.length && !edge.test(found[b])) b++;
  if (a >= b) return text;
  return [text.slice(0, at + a), h('span.bad', {}, found.slice(a, b)), text.slice(at + b)];
}

function cells(r, x) {
  const t = TOOLS[r.tool];
  if (t.words) return [x.jo || '', h('span.bad', {}, x.found.trim()), choices(x).map((s) => s.trim()).join(' / ')];
  // 근거는 줄에 마우스를 올리면 보인다(표가 좁아지지 않게).
  const text = x.text;
  if (r.tool === 'citedby') return [x.amend ? [text, ' ', x.done ? h('span.muted', {}, '부칙에 넣었습니다') : h('button.b.small', { type: 'button', onclick: (e) => { e.stopPropagation(); amendOther(x); } }, '부칙에 고치는 문장 넣기')] : text];
  if (r.tool === 'papers') return [KIND[x.kind], text];
  const f = fixOf(x);
  return [KIND[x.kind], x.jo || '', marked(text, f), f ? fixWord(f) : '',
    f ? h('button.b.small', { type: 'button', onclick: (e) => { e.stopPropagation(); fix(x, f); } }, '바꾸기') : ''];
}

// 이름이나 조 번호가 바뀔 때 그것을 적은 자치법규를 고치는 문장을 부칙 「다른 조례의 개정」에 넣는다.
// 한 자치법규의 고칠 곳을 한꺼번에 넣으므로 같은 자치법규 줄은 모두 넣은 것으로 한다.
async function amendOther(x) {
  const v = await act('cited_amend', { seq: x.amend });
  if (!v) return;
  if (v.said) toast(v.said.join(' '));
  for (const y of st.review?.items || []) if (y.amend === x.amend) y.done = true;
  x.done = true;
  render();
}

// 줄 안 「바꾸기」 단추의 Enter는 단추 것이다.
function row(key, fn) {
  const a = press(key, fn);
  const down = a.onkeydown;
  return { ...a, onkeydown: (e) => { if (e.target === e.currentTarget) down(e); } };
}

// 줄바꿈 없이 좁게 둘 칸.
const NARROW = ['오류 유형', '검사 항목', '조문', '서류'];

function table(r) {
  const heads = cols(r);
  return h('table.rvtab', {},
    h('thead', {}, h('tr', {}, heads.map((c) => h('th', {}, c)))),
    h('tbody', {}, r.items.map((x, i) => h('tr' + (i === r.sel && TOOLS[r.tool].words ? '.on' : ''),
      { ...row('rv-' + i, () => choose(r, i)), title: x.basis || (x.id || x.place ? '누르면 그 자리로 갑니다' : null) },
      h('td.n', {}, String(i + 1)), cells(r, x).map((c, j) => h(NARROW.includes(heads[j + 1]) ? 'td.w' : 'td', {}, c))))));
}

function progress(r) {
  const s = r.step;
  return h('div.rvbusy', { role: 'status' },
    h('span', {}, r.stop ? '멈추는 중…' : s ? `${s.label} ${s.done}/${s.total}` : '검사하는 중…'),
    h('progress', { max: s?.total || 1, value: s?.done || 0 }),
    h('button.b.small', { type: 'button', disabled: !!r.stop, onclick: () => { r.stop = true; render(); } }, '중지'));
}

// 끝까지 못 본 것만 알린다.
function notes(r) {
  if (r.busy) return [];
  if (r.waiting) return [h('p.rvnote', {}, st.spell?.running ? '맞춤법 검사기를 받는 중입니다. 다 받으면 검사합니다.' : '맞춤법 검사기를 받지 않아 검사하지 못했습니다.')];
  const said = [];
  if (r.stop) said.push('중지해서 끝까지 보지 못했습니다.');
  else if (r.offline) said.push('인터넷에 연결되지 않아 끝까지 보지 못했습니다.');
  if (!r.items.length && !said.length) said.push('고칠 곳이 없습니다.');
  return said.map((t) => h('p.rvnote', {}, t));
}

function articleChecks(r) {
  const flip = (k, yes) => {
    yes ? articleOn.add(k) : articleOn.delete(k);
    keep('articleChecks', [...articleOn]);
    run('article');
  };
  return h('div.rvopts', {}, h('span.rvk', {}, '검사 항목'),
    ARTICLE.map((k) => h('label.ck', {},
      h('input', { type: 'checkbox', checked: articleOn.has(k), disabled: r.busy, onchange: (e) => flip(k, e.target.checked) }),
      k === 'cite' ? '인용 법령(인터넷)' : KIND[k])));
}

export function reviewPane() {
  const r = st.review;
  if (!r) return h('div.pane.review', {}, h('div.ph', {}, h('span.pc.main', {}, '검토')), h('div.rv-scroll', {}, h('p.empty', {}, '위 단추 줄에서 검사를 고르세요.')));
  const t = TOOLS[r.tool];
  return h('div.pane.review', {},
    h('div.ph', {}, h('span.pc.main', {}, `${t.name} 결과`),
      !r.busy && !r.waiting ? h('small.cnt', {}, `전체 ${r.items.length}건`) : null,
      h('button.b.small.push', { type: 'button', disabled: !!r.busy || (!!r.waiting && !!st.spell?.running), onclick: () => openTool(r.tool) }, '다시 검사')),
    r.tool === 'article' ? articleChecks(r) : null,
    r.busy ? progress(r) : null,
    h('div.rv-scroll', {}, notes(r), r.items.length ? table(r) : null),
    t.words && r.items.length && !r.busy ? picker(r) : null);
}

// 맞춤법 검사기 받기: 몇 분 걸려 프로그램 쪽 스레드에서 받고, 여기서는 1초마다 진행을 묻는다.
const POLL_MS = 1000;

async function spellStatus() {
  try {
    st.spell = await call('spell_status');
  } catch (e) {
    toast(e);
    return;
  }
  const s = st.spell;
  if (s.running) setTimeout(spellStatus, POLL_MS);
  else if (st.review?.waiting) {
    // 다 받았으면 바로 검사한다. 취소했거나 받지 못했으면 그렇다고 남긴다.
    if (s.installed) return run('spell');
    if (s.err) toast(s.err);
  }
  render();
}

async function spellInstall() {
  try {
    st.spell = await call('spell_install');
  } catch (e) {
    toast(e);
    return;
  }
  render();
  setTimeout(spellStatus, POLL_MS);
}

async function spellCancel() {
  try {
    st.spell = await call('spell_cancel');
  } catch (e) {
    toast(e);
  }
  render();
}

function askSpell() {
  const layer = document.getElementById('layer');
  const answer = (yes) => {
    layer.replaceChildren();
    st.review = { tool: 'spell', items: [], waiting: true };
    if (yes) spellInstall();
    else render();
  };
  const close = () => answer(false);
  const yes = () => answer(true);
  layer.replaceChildren(dlg('', close,
    h('h3', {}, '맞춤법 검사기 받기'),
    h('p', {}, `맞춤법 검사를 하려면 검사기를 받아야 합니다(약 ${st.spell?.mb ?? 502}MB). 받으시겠습니까?`),
    h('p.say', {}, '받은 뒤에는 이 컴퓨터 안에서만 검사하고, 글을 밖으로 보내지 않습니다.'),
    h('div.row', {}, h('button.b.p', { type: 'button', onclick: yes }, '받기'), h('button.b', { type: 'button', onclick: close }, '취소'))));
  layer.querySelector('.dlg button.p')?.focus();
}

function spellBusy() {
  const s = st.spell;
  if (!s?.running) return null;
  const mb = (n) => Math.round(n / 1e6);
  return h('span.rvdl', { role: 'status' },
    `받는 중 ${mb(s.done)}/${mb(s.total)}MB`,
    h('progress', { max: s.total || 1, value: s.done }),
    h('button.b.small', { type: 'button', onclick: spellCancel }, '취소'));
}

// 검토 탭의 단추 줄.
export function reviewTools() {
  if (st.spell === undefined) {
    st.spell = null;
    spellStatus();
  }
  const r = st.review;
  return h('div.grp', {}, Object.entries(TOOLS).map(([k, t]) => [
    h('button.b' + (r?.tool === k ? '.on' : ''), { type: 'button', 'aria-pressed': r?.tool === k, disabled: !!r?.busy, onclick: () => openTool(k) }, t.name),
    k === 'spell' ? spellBusy() : null,
  ]));
}

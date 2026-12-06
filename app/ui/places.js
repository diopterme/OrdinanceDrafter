// 부칙(③ 1~3), 별표ㆍ서식(③ 4~5), 제안이유ㆍ주요내용(③ 6~7).
import { h, btn, later } from './dom.js';
import { st, act, render, grow, toast } from './app.js';
import { pick, call } from './bridge.js';

const ITEM_NAMES = {
  ValidPeriod: '유효기간', RepealOther: '다른 조례의 폐지', Preparation: '시행 준비행위', Application: '적용례',
  Special: '특례', Transition: '경과조치', AmendOther: '다른 조례의 개정', Relation: '다른 법령과의 관계',
};
const ANNEX_KINDS = [['Byeolpyo', '별표'], ['Seosik', '별지 서식']];
const BLANK = /○+(?:년|월|일)?|∼|제○조/g;

// ── 부칙 ──────────────────────────────────────────
// 「공포 후 ○개월」 옆 공포 예정일. 화면에서만 쓰는 계산이라 저장하지 않는다.
let promDate = '';

function effPreview(n, unit) {
  const out = h('span.effout', {});
  async function show() {
    out.textContent = '';
    if (!promDate) return;
    try {
      const r = await call('eff_calc', { prom: promDate.replaceAll('-', ''), n: +n.value, unit: unit.value });
      if (r.date) out.textContent = `→ 시행일 ${r.date}`;
    } catch {
      // 날짜가 아니면 비워 둔다.
    }
  }
  const prom = h('input', { type: 'date', value: promDate, title: '공포 예정일을 넣으면 실제 시행일을 보여 줍니다', onchange: () => { promDate = prom.value; show(); } });
  show();
  return h('span.effcalc', {}, ' 공포 예정일 ', prom, ' ', out);
}

function dateEditor(d, onchange) {
  const kind = h('select', { onchange: () => {
    if (kind.value === 'on' && !on.value) {
      box.replaceChildren(kind, on);
      on.showPicker?.();
      return;
    }
    onchange(read());
  } },
    h('option', { value: 'prom', selected: d.k === 'prom' }, '공포한 날'),
    h('option', { value: 'after', selected: d.k === 'after' }, '공포 후 ○개월 등'),
    h('option', { value: 'on', selected: d.k === 'on' }, '날짜 직접'));
  const n = h('input.num', { type: 'number', min: 1, max: 99, value: d.n || 6, onchange: () => onchange(read()) });
  const unit = h('select', { onchange: () => onchange(read()) },
    [['Month', '개월'], ['Day', '일'], ['Year', '년']].map(([k, t]) => h('option', { value: k, selected: (d.unit || 'Month') === k }, t)));
  const iso = d.d && d.d.length === 8 ? `${d.d.slice(0, 4)}-${d.d.slice(4, 6)}-${d.d.slice(6)}` : '';
  const on = h('input', { type: 'date', value: iso, onchange: () => onchange(read()) });
  function read() {
    const k = kind.value;
    if (k === 'after') return { k, n: +n.value, unit: unit.value };
    if (k === 'on') return on.value ? { k, d: on.value.replaceAll('-', '') } : null;
    return { k };
  }
  const box = h('span.date', {}, kind, d.k === 'after' ? [n, unit, ' 지난 날', effPreview(n, unit)] : null, d.k === 'on' ? on : null);
  return box;
}

function sameDate(a, b) {
  return a.k === b.k && (a.n || 0) === (b.n || 0) && (a.unit || '') === (b.unit || '') && (a.d || '') === (b.d || '');
}

function effTable(ad) {
  // 줄 = 날짜 하나. 첫 줄은 따로 고르지 않은 조 모두.
  const groups = [];
  for (const x of ad.perNode) {
    const g = groups.find((g) => sameDate(g.date, x.date));
    if (g) g.ids.push(x.id); else groups.push({ date: x.date, ids: [x.id] });
  }
  const named = new Set(ad.perNode.map((x) => x.id));
  const jos = ad.jos.filter((j) => j.changed);
  const rest = jos.filter((j) => !named.has(j.id));
  const setDefault = (d) => d && act('eff_default', { date: d });
  const rows = [h('tr', {},
    h('td', {}, dateEditor(ad.default, setDefault)),
    h('td.jl', {}, rest.length ? rest.map((j) => h('span.chip', {}, j.name)) : h('span.muted', {}, jos.length ? '(모두 다른 날짜)' : '바뀐 조 모두')))];
  for (const g of groups) {
    rows.push(h('tr', {},
      h('td', {}, dateEditor(g.date, (d) => d && Promise.all(g.ids.map((id) => act('eff_node', { id, date: d }))))),
      h('td.jl', {}, g.ids.map((id) => {
        const j = ad.jos.find((x) => x.id === id);
        return h('span.chip.on', {}, j ? j.name : id, h('button.x', { title: '기본 날짜로', onclick: () => act('eff_node', { id, date: null }) }, '×'));
      }))));
  }
  const pickJo = h('select', { onchange: async (e) => { const id = +e.target.value; if (id) await act('eff_node', { id, date: { k: 'after', n: 6, unit: 'Month' } }); } },
    h('option', { value: '' }, '＋ 다른 날짜로 할 조 고르기 ▾'),
    rest.map((j) => h('option', { value: j.id }, j.name)));
  return h('div.eff', {},
    h('h3', {}, '시행일'),
    h('p.say', {}, '줄마다 「언제부터」와 「어느 조」를 고릅니다. 가장 많은 조가 따르는 날짜가 원칙 날짜가 되고, 나머지는 「다만, …」으로 들어갑니다.'),
    h('table.efft', {}, h('thead', {}, h('tr', {}, h('th', {}, '언제부터'), h('th', {}, '어느 조'))), h('tbody', {}, rows)),
    rest.length ? pickJo : null);
}

// 견본 글의 ○ㆍ∼를 노랗게 보이는 뒤판.
function marked(text) {
  const out = [];
  let at = 0;
  for (const m of text.matchAll(BLANK)) {
    out.push(text.slice(at, m.index), h('mark', {}, m[0]));
    at = m.index + m[0].length;
  }
  out.push(text.slice(at) + '\n');
  return out;
}

// {{ref:12}} ↔ ⟦제7조⟧
function toScreen(body, ad) {
  return body.replace(/\{\{ref:(\d+)\}\}/g, (all, id) => {
    const j = ad.jos.find((x) => x.id === +id);
    return j && j.label ? `⟦${j.label}⟧` : all;
  });
}
function fromScreen(body, ad) {
  return body.replace(/⟦([^⟧]+)⟧/g, (all, label) => {
    const j = ad.jos.find((x) => x.label === label);
    return j ? `{{ref:${j.id}}}` : all;
  });
}

function nextBlank(t, back) {
  const v = t.value;
  const ms = [...v.matchAll(BLANK)];
  if (!ms.length) return false;
  const pos = back ? t.selectionStart - 1 : t.selectionEnd;
  const m = back ? ms.reverse().find((m) => m.index < pos) || ms[0] : ms.find((m) => m.index >= pos) || ms[0];
  t.setSelectionRange(m.index, m.index + m[0].length);
  return true;
}

function itemCard(it, ad) {
  const send = (title, body) => later('item' + it.id, () => act('item_set', { id: it.id, title, body: fromScreen(body, ad) }));
  const title = h('input.ti.it' + (/[○∼]/.test(it.title) ? '.blank' : ''), { 'data-id': 'it' + it.id, 'data-f': 'ititle', value: it.title, oninput: (e) => { e.target.classList.toggle('blank', /[○∼]/.test(e.target.value)); send(e.target.value, body.value); } });
  const back = h('div.hl', {}, marked(toScreen(it.body, ad)));
  const body = h('textarea.tx.itb', {
    'data-id': 'it' + it.id, 'data-f': 'ibody', value: toScreen(it.body, ad), rows: 2,
    placeholder: '조문을 적으세요. 줄마다 한 항입니다.',
    oninput: (e) => { back.replaceChildren(...marked(e.target.value)); grow(e.target); send(title.value, e.target.value); },
    onkeydown: (e) => { if (e.key === 'Tab' && nextBlank(e.target, e.shiftKey)) e.preventDefault(); },
  });
  const ref = h('select.ref', { title: '조 번호를 연결해 두면 조가 옮겨도 번호가 따라갑니다', onchange: (e) => {
    const j = ad.jos.find((x) => x.id === +e.target.value);
    e.target.value = '';
    if (!j) return;
    const s = body.selectionStart, en = body.selectionEnd;
    body.value = body.value.slice(0, s) + `⟦${j.label}⟧` + body.value.slice(en);
    body.dispatchEvent(new Event('input'));
  } }, h('option', { value: '' }, '조 번호 넣기 ▾'), ad.jos.filter((j) => !j.deleted).map((j) => h('option', { value: j.id }, j.name)));
  return h('div.item', {},
    h('div.ih', {}, h('span.kindtag', {}, ITEM_NAMES[it.kind] || ''), '제○조(', title, ')', h('span.sp'), ref,
      btn('x', '빼기', () => act('item_remove', { id: it.id }))),
    h('div.hlwrap', {}, back, body),
    h('p.say.tiny', {}, '노란 칸은 꼭 채울 곳입니다. Tab을 누르면 다음 노란 칸으로 갑니다.'));
}

function addMenu(ad) {
  const preview = h('div.preview', {}, h('span.muted', {}, '종류에 마우스를 올리면 견본이 보입니다.'));
  const list = h('div.addlist', {}, ad.templates.map((t) => h('button.b.addk', {
    onmouseenter: () => preview.replaceChildren(h('b', {}, `제○조(${t.title})`), ' ', t.body ? marked(t.body) : h('span.muted', {}, '(글은 직접 적습니다)')),
    onclick: async () => { st.addOpen = false; await act('item_add', { kind: t.kind }); },
  }, ITEM_NAMES[t.kind])));
  return h('div.addbox', {}, list, preview);
}

export function renderAddenda(v) {
  const ad = v.addendum;
  const left = h('div.pane.form', {},
    h('div.ph', {}, h('span.pc.main', {}, '부칙')),
    h('div.fscroll', {},
      v.meta.work === 'Enactment' || v.meta.work === 'Repeal' ? h('div.eff', {}, h('h3', {}, '시행일'), dateEditor(ad.default, (d) => d && act('eff_default', { date: d }))) : effTable(ad),
      v.meta.work === 'Repeal' ? null : h('div.items', {},
        h('h3', {}, '그 밖의 조'),
        ad.items.map((it) => itemCard(it, ad)),
        st.addOpen ? addMenu(ad) : btn('plus', '조 추가 ▾', () => { st.addOpen = true; render(); }),
        h('p.say', {}, '조 순서(시행일 → 유효기간 → … → 경과조치 → 다른 조례의 개정)는 프로그램이 맞춥니다.'))));
  return h('div.split', {}, left, docPane('부칙 모양', h('div.doc', {}, h('p.dt.ad', {}, v.addenda.title), v.addenda.lines.map((l) => h('p', {}, l)))));
}

function docPane(name, doc) {
  return h('div.pane.result', {}, h('div.ph', {}, h('span.pc.main', {}, name)), h('div.res-scroll', {}, doc));
}

// ── 별표ㆍ서식 ─────────────────────────────────────
const ST = { new: '새로 넣음', del: '지움', mod: '바뀜', same: '' };

function annexRow(a) {
  if (st.editAnnex === a.id) return annexEdit(a);
  const tools = a.deleted
    ? [btn('back', '되살리기', () => act('annex_restore', { id: a.id }))]
    : [
        btn('doc', '한글로 열기', () => act('annex_open', { id: a.id }), { disabled: !a.file, title: a.file ? '한글에서 고쳐 저장하면 저절로 받아 옵니다' : '원본 파일이 없습니다' }),
        btn('file', '파일 바꾸기', async () => { const path = await pick('annex'); if (path) act('annex_replace', { id: a.id, path }); }),
        btn('gear', '이름ㆍ번호', () => { st.editAnnex = a.id; render(); }),
        btn('x', '지우기', () => act('annex_delete', { id: a.id })),
      ];
  return h('div.arow' + (a.deleted ? '.gone' : ''), {},
    h('b.al', {}, a.label), h('span.at', {}, a.title),
    h('span.af', {}, a.file ? a.file.toUpperCase() : '파일 없음'),
    a.watching ? h('span.watch', {}, '한글에서 여는 중 · 저장하면 받아 옴') : null,
    ST[a.status] ? h('span.tag.t-' + (a.status === 'del' ? 'del' : a.status === 'new' ? 'new' : 'mod'), {}, ST[a.status]) : null,
    h('span.tools.inrow', {}, tools));
}

function annexEdit(a) {
  const kind = h('select', {}, ANNEX_KINDS.map(([k, n]) => h('option', { value: k, selected: a.kind === k || (k === 'Seosik' && a.kind === 'Byeolji') }, n)));
  const main = h('input.num', { type: 'number', min: 0, value: a.main });
  const branch = h('input.num', { type: 'number', min: 0, value: a.branch });
  const title = h('input.wide', { value: a.title });
  const done = async () => {
    st.editAnnex = null;
    await act('annex_set', { id: a.id, kind: kind.value, main: +main.value, branch: +branch.value, title: title.value });
  };
  return h('div.arow.edit', {}, kind, ' 번호 ', main, ' 의 ', branch, h('small.muted', {}, '(0이면 번호 없음)'), title,
    h('button.b.p', { onclick: done }, '확인'), h('button.b', { onclick: () => { st.editAnnex = null; render(); } }, '취소'));
}

export function renderAnnex(v) {
  const add = async (kind) => {
    const path = await pick('annex');
    if (!path) return;
    const n = v.annexes.filter((a) => (kind === 'Byeolpyo') === (a.kind === 'Byeolpyo')).length + 1;
    act('annex_add', { kind, main: n, path });
  };
  return h('div.place.annex', {},
    h('h2', {}, '별표ㆍ서식'),
    h('p.say', {}, '「한글로 열기」로 고친 뒤 한글에서 저장하면 프로그램이 새 파일을 저절로 받아 옵니다. 일부개정은 바뀐 서식만 서류에 넣습니다.'),
    v.annexes.length ? h('div.alist2', {}, v.annexes.map(annexRow)) : h('p.muted', {}, '별표ㆍ서식이 없습니다.'),
    h('div.row', {}, btn('plus', '별표 넣기', () => add('Byeolpyo')), btn('plus', '서식 넣기', () => add('Seosik'))));
}

// ── 제안이유ㆍ주요내용 ──────────────────────────────
function lines(t) {
  return t.split('\n').map((x) => x.trim()).filter(Boolean);
}

export function renderReason(v) {
  const p = v.proposal;
  const reason = h('textarea.tx.box', { 'data-id': 'reason', 'data-f': 'reason', value: p.reason, placeholder: '예: 노인건강증진비 카드 사용처에 세탁업소를 더하려는 것임.', oninput: (e) => { grow(e.target); later('reason', () => act('proposal', { reason: e.target.value })); } });
  const points = h('textarea.tx.box', { 'data-id': 'points', 'data-f': 'points', value: p.points, placeholder: '가. …(안 제7조)\n나. …', oninput: (e) => { grow(e.target); later('points', () => act('proposal', { points: e.target.value })); } });
  const draft = async () => {
    if (p.points.trim() && !confirm('지금 적은 주요내용을 초안으로 바꿀까요?')) return;
    await act('draft_points');
  };
  const left = h('div.pane.form', {},
    h('div.ph', {}, h('span.pc.main', {}, '제안이유ㆍ주요내용')),
    h('div.fscroll', {},
      h('h3', {}, '제안이유'), reason,
      h('h3', {}, '주요내용', btn('doc', '초안 넣기', draft, { class: 'small', title: '바뀐 조로 「가. 제목(안 제4조의2 신설)」 꼴 초안을 만듭니다' })),
      points,
      h('p.say', {}, '두 글은 입법예고문과 의안에 함께 들어갑니다.')));
  const doc = h('div.doc', {},
    h('p', {}, '1. 제안이유'), lines(p.reason).map((l) => h('p.ind', {}, l)),
    h('p', {}, '2. 주요내용'), lines(p.points).map((l) => h('p.ind', {}, l)));
  return h('div.split', {}, left, docPane('서류에 찍힐 모양', doc));
}

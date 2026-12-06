// 결과 칸: 개정문(+부칙) ↔ 대비표 ↔ 참고(개정 이력). 결과는 명조(⑤ 4번).
import { h } from './dom.js';
import { st, render } from './app.js';
import { refsDoc } from './refs.js';

function amendDoc(v) {
  const a = v.amend;
  const selBlock = v.blocks.concat((v.oldAddenda || []).flatMap((a) => a.blocks)).find((b) => b.lines.some((l) => l.id === st.sel));
  const hit = new Set(selBlock ? selBlock.lines.map((l) => l.id) : []);
  return h('div.doc', {},
    h('p.dt', {}, a.title),
    a.lead ? h('p.lead', {}, a.lead) : null,
    a.sentences.map((s) => h('div.sen' + (s.ids.some((i) => hit.has(i)) ? '.hit' : ''), {},
      s.text ? h('p', {}, s.text) : null,
      s.quotes.map((q) => h('div.quote', {}, q.map((line) => h('p', {}, line)))))),
    !a.sentences.length && v.meta.work === 'Partial' ? h('p.empty', {}, '아직 고친 곳이 없습니다. 왼쪽 칸에서 조문을 고치면 여기 개정문이 바로 나옵니다.') : null,
    h('p.dt.ad', {}, v.addenda.title),
    v.addenda.lines.map((l) => h('p', {}, l)));
}

function spans(list) {
  return list.map((s) => (s.u != null ? h('u', {}, s.u) : s.d != null ? '-'.repeat(s.d) : s.t));
}

// 개정안ㆍ현행 칸 한 문단. 줄 나눔과 조각 폭(em)은 한글 대비표와 같게 Rust가 셌다(줄표 끝이 바뀐 글과 맞게).
function cellPara(p) {
  return h('div.xp', {}, p.lines.map((line, i) =>
    h('div.xl', { style: { paddingLeft: i ? p.hang + 'em' : null } }, line.map((s) => {
      const style = { width: s.w + 'em' };
      if (s.d != null) return h('span.xd', { style }, Array.from({ length: s.d }, () => h('i', {}, '-')));
      return h(s.u != null ? 'u.xs' : 'span.xs', { style }, s.u ?? s.t);
    }))));
}

function compareTable(v) {
  const t = v.table;
  if (!t.available) return h('div.doc', {}, h('p.empty', {}, '대비표는 일부개정에서만 만듭니다. 전부개정ㆍ제정은 조례안 전문이 서류에 들어갑니다.'));
  if (!t.rows.length) return h('div.doc', {}, h('p.empty', {}, '아직 고친 곳이 없습니다.'));
  return h('div.doc', {},
    h('p.dt', {}, '신ㆍ구조문대비표'),
    h('table.cmp', {},
      h('thead', {}, h('tr', {}, h('th', {}, '현        행'), h('th', {}, '개   정   안'))),
      h('tbody', {}, t.rows.map((r) => h('tr' + (r.center ? '.center' : ''), {},
        h('td', {}, r.center ? r.cur.map((p) => h('p', {}, spans(p))) : r.cur.map(cellPara)),
        h('td', {}, r.center ? r.rev.map((p) => h('p', {}, spans(p))) : r.rev.map(cellPara)))))));
}

export function renderResult(v) {
  const tab = (k, n) => h('button.tab' + (st.result === k ? '.on' : ''), { onclick: () => { st.result = k; render(); } }, n);
  const isTable = st.result === 'table' && v.table.available;
  const body = st.result === 'refs' ? h('div.refs', {}, refsDoc(v)) : isTable ? compareTable(v) : amendDoc(v);
  const amendName = v.meta.work === 'Enactment' ? '조례안' : v.meta.work === 'Repeal' ? '폐지조례안' : '개정문';
  return h('div.pane.result', {},
    h('div.ph', {}, h('span.pc.main', {}, '결과'),
      h('div.tabs', {}, tab('amend', amendName), v.table.available ? tab('table', '대비표') : null, tab('refs', '참고'))),
    h('div.res-scroll', {}, body));
}

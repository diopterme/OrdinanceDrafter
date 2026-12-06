// 결과 칸 「참고」 탭(⑥ 7번): 개정 이력. 판 목록 → 판 본문을 하나씩 받기 → 고른 줄의 조가 바뀐 판.
import { h } from './dom.js';
import { st, render, toast } from './app.js';
import { call } from './bridge.js';

async function getList() {
  const r = { busy: true };
  st.revs = r;
  render();
  try {
    r.list = (await call('rev_list')).list;
  } catch (e) {
    r.err = String(e);
  }
  r.busy = false;
  if (st.revs === r) render();
}

async function getVersions() {
  const r = st.revs;
  r.busy = true;
  r.stop = false;
  r.done = 0;
  render();
  try {
    for (;;) {
      const got = await call('rev_fetch');
      if (st.revs !== r) return;
      r.done = got.done;
      render();
      if (got.done >= got.total || r.stop) break;
    }
  } catch (e) {
    toast(e);
  }
  r.busy = false;
  r.art = null;
  render();
}

// 고른 줄이 바뀌면 그 조의 이력을 다시 묻는다.
function article(r) {
  if (st.sel == null || r.busy) return null;
  if (r.art?.sel !== st.sel) {
    const sel = st.sel;
    r.art = { sel };
    call('rev_article', { id: sel }).then((a) => {
      if (st.revs === r && r.art?.sel === sel) {
        r.art = { sel, ...a };
        render();
      }
    }, toast);
  }
  return r.art;
}

const revLine = (x) => `${x.date} ${x.how}` + (x.number ? ` (${x.kind} 제${x.number}호)` : '');

// 고치기 전ㆍ뒤 글에서 바뀐 낱말(빈칸으로 나눈 것)에 표시. 같은 낱말의 최장 공통 부분열 밖이 바뀐 것.
function marked(a, b) {
  const ta = a.split(/(\s+)/);
  const tb = b.split(/(\s+)/);
  const wa = ta.map((t, i) => i).filter((i) => i % 2 === 0 && ta[i]);
  const wb = tb.map((t, i) => i).filter((i) => i % 2 === 0 && tb[i]);
  const n = wa.length;
  const m = wb.length;
  const L = Array.from({ length: n + 1 }, () => new Uint32Array(m + 1));
  for (let i = n - 1; i >= 0; i--) for (let j = m - 1; j >= 0; j--) L[i][j] = ta[wa[i]] === tb[wb[j]] ? L[i + 1][j + 1] + 1 : Math.max(L[i + 1][j], L[i][j + 1]);
  const ka = new Set();
  const kb = new Set();
  for (let i = 0, j = 0; i < n && j < m;) {
    if (ta[wa[i]] === tb[wb[j]]) { ka.add(wa[i++]); kb.add(wb[j++]); } else if (L[i + 1][j] >= L[i][j + 1]) i++; else j++;
  }
  const show = (t, keep) => t.map((x, i) => (i % 2 || !x || keep.has(i) ? x : h('mark', {}, x)));
  return [show(ta, ka), show(tb, kb)];
}

function changeView(c) {
  const [ma, mb] = c.before != null && c.after != null ? marked(c.before, c.after) : [c.before, c.after];
  const text = (s, none) => (s == null ? h('p.empty', {}, none) : h('div.revtext', {}, s));
  return h('section.revc', {},
    h('h4', {}, revLine(c.rev)),
    c.rev.how.includes('전부개정') ? h('p.say', {}, '전부개정 판이라 조 번호가 바뀌었을 수 있습니다. 같은 번호의 조끼리 견주었습니다.') : null,
    h('div.revpair', {},
      h('div', {}, h('b', {}, '고치기 전'), text(ma, '이 판에서 새로 생긴 조입니다.')),
      h('div', {}, h('b', {}, '고친 뒤'), text(mb, '이 판에서 없어진 조입니다.'))));
}

function articlePart(r) {
  const done = r.done ?? 0;
  if (done < r.list.length) {
    if (r.busy) {
      return h('div.rvbusy', { role: 'status' },
        h('span', {}, r.stop ? '멈추는 중…' : `판 받는 중 ${done}/${r.list.length}`),
        h('progress', { max: r.list.length, value: done }),
        h('button.b.small', { type: 'button', disabled: !!r.stop, onclick: () => { r.stop = true; render(); } }, '중지'));
    }
    return h('div', {},
      h('p.say', {}, `조마다 언제 어떻게 바뀌었는지 보려면 판 ${r.list.length}개의 본문을 모두 받아야 합니다.` + (done ? ` 지금 ${done}개 받았습니다.` : '')),
      h('button.b', { type: 'button', onclick: getVersions }, done ? '이어 받기' : '조마다 바뀐 판 보기'));
  }
  const a = article(r);
  if (!a || a.jo === undefined) return h('p.empty', {}, '찾는 중…');
  if (a.jo === null) return h('p.empty', {}, '왼쪽 고치는 칸에서 현행 조례에 있던 조의 줄을 고르면, 그 조가 바뀐 판을 여기 보입니다.');
  return h('div', {},
    h('h3.revh', {}, `${a.jo}가 바뀐 판`),
    a.changes.length ? a.changes.map(changeView) : h('p.empty', {}, `${a.oldest.date} ${a.oldest.how} 뒤로 바뀐 적이 없습니다.`));
}

export function refsDoc(v) {
  if (!v.meta.effective) return h('p.empty', {}, '국가법령정보센터에서 이름으로 받은 조례만 개정 이력을 볼 수 있습니다.');
  const r = st.revs;
  if (!r) {
    return h('div', {},
      h('p.say', {}, '이 조례가 지금까지 언제 어떻게 고쳐졌는지 국가법령정보센터에서 받아 봅니다. 인터넷이 필요합니다.'),
      h('button.b.p', { type: 'button', onclick: getList }, '개정 이력 받기'));
  }
  if (r.busy && !r.list) return h('p.empty', {}, '개정 이력을 받는 중…');
  if (r.err) return h('div', {}, h('p.empty', {}, r.err), h('button.b', { type: 'button', onclick: getList }, '다시 받기'));
  return h('div', {},
    h('h3.revh', {}, `개정 이력 ${r.list.length}건`),
    h('ol.revlist', {}, r.list.map((x) => h('li', {}, revLine(x), x.effective ? h('small', {}, ` 시행 ${x.effective}`) : null))),
    articlePart(r));
}

// 시작 화면(① 1번): 이름으로 찾기 | 텍스트 파일 넣기ㆍ새로 만들기, 아래 하던 작업.
import { call, pick } from './bridge.js';
import { h, icon, btn, dotted } from './dom.js';
import { st, act, toast, render } from './app.js';

// k: 조례ㆍ규칙. 받침이 있으면 「을」.
function kinds(k) {
  const c = k.charCodeAt(k.length - 1) - 0xac00;
  const eul = c >= 0 && c % 28 ? '을' : '를';
  return [
    ['Partial', '일부개정', '몇 조만 고칩니다'],
    ['Full', '전부개정', `${k} 전체를 새로 씁니다`],
    ['Repeal', '폐지', `${k}${eul} 없앱니다`],
  ];
}

// 이름이 꼭 맞으면 바로 받고, 여럿이 걸리면 목록(hits)을 보여 고르게 한다.
async function find(input, button) {
  button.disabled = true;
  button.querySelector('span').textContent = '찾는 중…';
  await load({ name: input.value });
}

async function load(args) {
  try {
    const r = await call('fetch', args);
    st.home.hits = r.hits ? r : null;
    st.home.found = r.hits ? null : r;
    st.home.kind = 'Partial';
  } catch (e) {
    toast(e);
  }
  render();
}

function hitList(r) {
  return h('div.hits', {},
    h('p.say', {}, r.total > r.hits.length ? `${r.total}건 중 앞 ${r.hits.length}건입니다. 지역 이름을 함께 적으면 줄어듭니다.` : `${r.total}건이 있습니다. 고르세요.`),
    r.hits.map((x) => h('button.hit', { type: 'button', onclick: (e) => { e.currentTarget.disabled = true; load({ seq: x.seq }); } },
      h('b', {}, x.title), h('small', {}, [x.area, x.kind, x.number, x.date ? `공포 ${dotted(x.date) || x.date}` : null].filter(Boolean).join(' · ')))));
}

async function importText() {
  const path = await pick('text');
  if (!path) return;
  try {
    st.home.found = await call('import_text', { path });
    st.home.kind = 'Partial';
  } catch (e) {
    toast(e);
  }
  render();
}

function foundCard(f) {
  const facts = [
    f.effective ? `시행 ${dotted(f.effective) || f.effective}` : null,
    f.promulgation ? `공포 제${f.promulgation}호` : null,
    `${f.jo}개 조`,
    f.annexes ? `별표ㆍ서식 ${f.annexes}개` : null,
    !f.fromWeb ? '텍스트 파일에서 읽음' : f.via === 'official' ? '공식 창구(인증키)로 받음' : '국가법령정보센터 검색 화면에서 받음',
  ].filter(Boolean);
  return h('div.found', {},
    h('div.ft', {}, f.title || '(제목 없음)'),
    h('div.ff', {}, facts.join(' · ')),
    f.note ? h('p.warnline', {}, '⚠ ' + f.note) : null,
    h('div.kinds', {}, kinds(f.lawKind || '조례').map(([k, name, say]) =>
      h('label.kind' + (st.home.kind === k ? '.on' : ''), {},
        h('input', { type: 'radio', name: 'kind', checked: st.home.kind === k, onchange: () => { st.home.kind = k; render(); } }),
        h('b', {}, name), h('small', {}, say)))),
    h('button.b.p.big', { onclick: (e) => {
      // 별표가 많으면 몇 초 걸린다. 그동안 눌린 것이 보이게 한다.
      e.currentTarget.disabled = true;
      e.currentTarget.textContent = f.annexes ? `받는 중… 별표ㆍ서식 ${f.annexes}개` : '여는 중…';
      act('begin', { work: st.home.kind });
    } }, '시작'));
}

function newCard() {
  if (!st.home.newing) {
    return btn('new', '새로 만들기(제정)', () => { st.home.newing = true; render(); document.querySelector('#newname')?.focus(); }, { class: 'wide' });
  }
  const input = h('input', { id: 'newname', placeholder: '예: ○○군 청년 기본 조례', onkeydown: (e) => { if (e.key === 'Enter') go(); } });
  const go = () => act('new', { name: input.value });
  return h('div.newbox', {}, h('label', { for: 'newname' }, '새 조례 이름'), input, h('div.row', {}, h('button.b.p', { onclick: go }, '시작'), h('button.b', { onclick: () => { st.home.newing = false; render(); } }, '취소')));
}

export function renderHome() {
  const input = h('input', { id: 'findname', placeholder: '예: ○○군 노인건강증진비 지원 조례', value: st.home.query || '', oninput: (e) => (st.home.query = e.target.value) });
  const findBtn = btn('search', '찾기', () => find(input, findBtn), { class: 'p' });
  input.addEventListener('keydown', (e) => { if (e.key === 'Enter') find(input, findBtn); });
  const recent = st.home.recent || [];
  return h('div.home', {},
    h('header.hhead', {}, h('h1', {}, '조례안 생성기'), h('p', {}, '현행 조례를 불러와 고치면 개정문ㆍ대비표ㆍ입법예고문ㆍ의안을 한글 파일로 만들어 줍니다.')),
    h('div.hgrid', {},
      h('section.card', {},
        h('h2', {}, '조례 이름으로 찾기'),
        h('p.say', {}, '국가법령정보센터에서 현행 조례를 받아 옵니다. 이름 일부만 적으면 찾은 목록에서 고릅니다.'),
        h('div.row', {}, input, findBtn),
        st.home.found ? foundCard(st.home.found) : st.home.hits ? hitList(st.home.hits) : null),
      h('section.card.side', {},
        h('h2', {}, '다른 방법'),
        btn('file', '텍스트 파일 넣기', importText, { class: 'wide' }),
        h('p.say', {}, '인터넷이 안 될 때: 자치법규정보시스템에서 조례를 열고 「저장 → 텍스트」로 받은 파일을 넣습니다.'),
        newCard())),
    h('section.card.recent', {},
      h('h2', {}, '하던 작업'),
      recent.length ? h('div.rlist', {}, recent.map((r) => h('button.ri', { type: 'button', title: r.path, onclick: () => act('open', { path: r.path }) }, icon('file'), h('b', {}, r.name), h('small', {}, r.path))))
        : h('p.say', {}, '아직 저장한 작업이 없습니다.'),
      btn('file', '다른 작업 파일 열기', async () => { const p = await pick('open'); if (p) act('open', { path: p }); })));
}

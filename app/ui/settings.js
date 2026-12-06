// 설정(④ 7~8, ⑤): 한 장에 묶음 넷. 바꾸면 바로 쓴다. 처음 켤 때는 지역ㆍ소속만 묻는 작은 창.
import { h, dlg, btn, later } from './dom.js';
import { st, render, toast } from './app.js';
import { call } from './bridge.js';

const FONTS = { small: '13px', normal: '15px', large: '17px', larger: '19px' };
const FONT_ORDER = ['small', 'normal', 'large', 'larger'];

// 설정의 「화면」 묶음을 화면에 입힌다.
export function applyLook(s) {
  if (!s) return;
  document.documentElement.dataset.theme = s.theme || 'navy';
  document.documentElement.style.setProperty('--fs', FONTS[s.font] || FONTS.normal);
}

export async function saveSettings(values) {
  try {
    const r = await call('settings_set', { values });
    st.settings = r.settings || r;
    if (r.meta) st.v = r;
    applyLook(st.settings);
    render();
  } catch (e) {
    toast(e);
  }
}


function text(s, key, label, hint, ph) {
  return h('label.fr', {}, h('span.fl', {}, label),
    h('input', { 'data-id': 'set', 'data-f': key, value: s[key] || '', placeholder: ph || '', oninput: (e) => later(key, () => saveSettings({ [key]: e.target.value })) }),
    hint ? h('span.fh', {}, hint) : null);
}

function choice(s, key, label, opts) {
  return h('div.fr', {}, h('span.fl', {}, label), h('div.chs', {}, opts.map(([v, n, say]) =>
    h('label.chc' + (s[key] === v ? '.on' : ''), {},
      h('input', { type: 'radio', name: key, checked: s[key] === v, onchange: () => saveSettings({ [key]: v }) }), h('b', {}, n), say ? h('small', {}, say) : null))));
}

function names(s) {
  const n = s.names;
  if (!s.local) return h('p.say', {}, '지역을 적으면 기관 이름이 저절로 정해집니다.');
  if (!n.ok) return h('p.warnline', {}, '⚠ 지역 이름 끝이 군ㆍ시ㆍ구ㆍ도여야 단체장 이름을 정할 수 있습니다.');
  return h('p.names', {}, `${n.office} · ${n.head} · ${n.resident} · ${n.council} · ${n.chair}`);
}

function group(title, key, body) {
  return h('section.sg', {}, h('div.sgh', {}, h('h3', {}, title), h('button.b.small', { onclick: () => call('settings_reset', { group: key }).then((r) => { st.settings = r.settings || r; if (r.meta) st.v = r; applyLook(st.settings); render(); }).catch(toast) }, '처음 값으로')), body);
}

export function renderSettings() {
  const s = st.settings || {};
  return h('div.dim', { onclick: (e) => { if (e.target === e.currentTarget) { st.settingsOpen = false; render(); } } },
    h('div.sheet', { role: 'dialog' },
      h('div.sheeth', {}, h('h2', {}, '설정'), h('span.say', {}, '바꾸면 바로 쓰입니다. 이 컴퓨터에만 남습니다.'), h('button.b', { onclick: () => { st.settingsOpen = false; render(); } }, '닫기')),
      h('div.sheetb', {},
        group('지역ㆍ소속', 'place', [
          text(s, 'local', '지역', null, '예: ○○군'),
          names(s),
          choice(s, 'affil', '소속', [['office', s.names?.office || '○○군청', '군청에서 씁니다'], ['council', s.names?.council || '○○군의회', '의회에서 씁니다']]),
        ]),
        group('공식 창구 인증키', 'law', [
          h('p.say', {}, '넣으면 조례를 국가법령정보 공식 창구로 먼저 받고, 안 되면 검색 화면으로 받습니다. 비워 두어도 됩니다.'),
          text(s, 'oc', '인증키', '국가법령정보 공동활용(open.law.go.kr)에 가입하고 Open API 사용을 신청한 아이디. 비밀번호는 넣지 않습니다.', '가입 아이디'),
        ]),
        group('부서ㆍ연락처', 'contact', [
          h('p.say', {}, '입법예고문 끝에 들어갑니다. 새 작업을 시작할 때 이 값으로 채우고, 작업에서 고친 값은 그 작업에만 남습니다.'),
          text(s, 'dept', '부서'), text(s, 'email', '전자우편'), text(s, 'address', '주소'), text(s, 'fax', '팩스'), text(s, 'phone', '전화'),
        ]),
        group('늘 쓰는 근거', 'basis', [
          h('p.say', {}, '입법예고문 근거에 법률과 함께 적을 조문입니다. 없으면 비워 둡니다.'),
          text(s, 'basis_office', '군청 공고', '예: 「○○군 자치법규의 입법에 관한 조례」 제4조'),
          text(s, 'basis_council', '의회 공고', '예: 「○○군의회 회의규칙」 제19조의2'),
        ]),
        group('화면', 'screen', [
          choice(s, 'buttons', '넣기ㆍ지우기 단추', [['row', '맨 위 도구 모음', '저장 단추 밑에 고치기 단추가 늘 보입니다'], ['menu', '마우스 오른쪽 메뉴만', '도구 모음을 숨기고 줄에서 오른쪽 단추를 누릅니다']]),
          choice(s, 'theme', '색', [['navy', '남색', '흰ㆍ옅은 회색 바탕(기본)'], ['old', '하늘색', '옛 프로그램 같은 색'], ['paper', '미색 종이', '초록 강조']]),
          choice(s, 'font', '글 크기', [['small', '작게'], ['normal', '보통'], ['large', '크게'], ['larger', '더 크게']]),
          h('p.say', {}, 'Ctrl을 누른 채 마우스 휠을 굴려도 글 크기가 바뀝니다.'),
        ]),
        group('한글 파일', 'hwpx', [
          choice(s, 'body_font', '개정문ㆍ부칙 글꼴', [['신명조', '신명조', '기존 법령안편집기와 같습니다(기본)'], ['한양신명조', '한양신명조', '제목ㆍ대비표와 같은 글꼴']]),
        ]))));
}

// 처음 켤 때(④ 8번): 지역ㆍ소속만.
export function renderFirst() {
  const s = st.settings || {};
  const preview = h('p.say', {}, '지역을 적으면 기관 이름이 저절로 정해집니다.');
  const showNames = () => later('firstnames', async () => {
    try {
      const n = await call('names_preview', { local: local.value.trim() });
      preview.className = n.ok ? 'names' : local.value.trim() ? 'warnline' : 'say';
      preview.textContent = n.ok ? `${n.office} · ${n.head} · ${n.council}` : local.value.trim() ? '⚠ 지역 이름 끝이 군ㆍ시ㆍ구ㆍ도여야 단체장 이름을 정할 수 있습니다.' : '지역을 적으면 기관 이름이 저절로 정해집니다.';
    } catch {
      // 미리 보기만 못 할 뿐 시작에는 지장이 없다.
    }
  }, 200);
  const go = async () => {
    if (!local.value.trim()) return toast('지역을 적어 주세요');
    st.firstDone = true;
    await saveSettings({ local: local.value.trim(), affil });
  };
  const local = h('input', { placeholder: '예: ○○군', value: s.local || '', oninput: showNames, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) go(); } });
  let affil = s.affil || 'office';
  const pickAffil = (v) => { affil = v; };
  if (local.value) showNames();
  return dlg('.first', null,
    h('h3', {}, '처음 한 번만 적습니다'),
    h('p.say', {}, '서류에 들어갈 기관 이름을 정합니다. 나중에 설정에서 바꿀 수 있습니다.'),
    h('label.fr', {}, h('span.fl', {}, '지역'), local),
    preview,
    h('div.fr', {}, h('span.fl', {}, '소속'), h('div.chs', {},
      [['office', '군청ㆍ시청ㆍ구청'], ['council', '의회']].map(([v, n]) =>
        h('label.chc', {}, h('input', { type: 'radio', name: 'firstaffil', checked: affil === v, onchange: () => pickAffil(v) }), h('b', {}, n))))),
    h('div.row', {}, h('button.b.p', { onclick: go }, '시작하기')));
}

// Ctrl+마우스 휠로 글 크기(⑤ 3번).
export function wheelFont(e) {
  if (!e.ctrlKey || !st.settings) return;
  e.preventDefault();
  stepFont(e.deltaY < 0 ? 1 : -1);
}

// 글 크기를 한 단계 키우거나(1) 줄인다(-1). 보기 메뉴ㆍCtrl+마우스 휠.
export function stepFont(d) {
  if (!st.settings) return;
  const i = FONT_ORDER.indexOf(st.settings.font || 'normal');
  const j = Math.max(0, Math.min(FONT_ORDER.length - 1, i + d));
  if (j !== i) later('wheel', () => saveSettings({ font: FONT_ORDER[j] }));
  st.settings = { ...st.settings, font: FONT_ORDER[j] };
  applyLook(st.settings);
}

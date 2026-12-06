// 「인용한 법령 조문 보기」: 고른 줄이 든 조가 가리킨 다른 법령 조의 글을 따로 연 창에서 보기만 한다.
// 국가법령정보센터에서 그 법령을 받아 온다(인용 법령 검사와 같은 길).
import { h, dlg } from './dom.js';
import { st, toast } from './app.js';
import { call } from './bridge.js';

let s = null;

function close() {
  s = null;
  document.getElementById('layer').replaceChildren();
}

const SAY = {
  offline: '인터넷에 연결되지 않아 받지 못했습니다.',
  nolaw: '국가법령정보센터에 이 이름의 법령이 없습니다. 이름이 틀렸거나 바뀌었거나 없어진 법령입니다.',
  nojo: '그 법령에 이 조가 없습니다. 조 번호가 틀렸거나 지워진 조입니다.',
};

function card(x) {
  return h('div.citecard', {},
    // 줄임말로 가리켰으면(「법 제12조」) 글에 적힌 대로도 보인다.
    h('div.citehead', {}, `「${x.law}」 ${x.jo}`, x.raw && !/^[「제]/.test(x.raw) ? h('span.muted', {}, ` (글에는 「${x.raw}」)`) : null),
    x.state === 'ok' ? h('div.citebody', {}, x.lines.map((l) => h('p', {}, l))) : h('p.warnline', {}, SAY[x.state] || ''));
}

function body() {
  if (s.err) return h('p.empty', {}, s.err);
  if (!s.list) return h('p.empty', {}, '국가법령정보센터에서 그 법령을 받는 중…');
  if (!s.list.length) return h('p.empty', {}, `${s.jo || '이 조'}에는 다른 법령의 조를 가리킨 곳이 없습니다.`);
  return h('div.citelist', {}, s.list.map(card));
}

function draw() {
  if (!s) return;
  document.getElementById('layer').replaceChildren(dlg('.cite', close,
    h('h3', {}, '인용한 법령 조문'),
    h('p.say', {}, `${s.jo || '고른 조'}에서 가리킨 다른 법령의 조를 지금 글 그대로 봅니다. 보기만 합니다.`),
    body(),
    h('div.row', {}, h('button.b', { type: 'button', onclick: close }, '닫기'))));
}

export async function openCites() {
  if (st.sel == null) return toast('고치는 칸에서 조 안의 줄을 먼저 고르세요');
  s = { id: st.sel };
  const me = s;
  draw();
  try {
    Object.assign(me, await call('cite_texts', { id: me.id }));
  } catch (e) {
    me.err = String(e);
  }
  if (s === me) draw();
}

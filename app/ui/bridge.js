// 화면 창(Tauri)이면 창의 처리로, 시험용 웹 서버면 /call/로 보낸다.
const T = window.__TAURI__;

// 보낸 차례대로 하나씩 처리한다(창 쪽 처리는 여러 스레드에서 돌 수 있다).
let queue = Promise.resolve();
export function call(cmd, args = {}) {
  const run = () => send(cmd, args);
  const p = queue.then(run, run);
  queue = p.catch(() => {});
  return p;
}

async function send(cmd, args) {
  if (T) return T.core.invoke('call', { cmd, args });
  const r = await fetch('/call/' + cmd, { method: 'POST', body: JSON.stringify(args) });
  const j = await r.json();
  if ('err' in j) throw j.err;
  return j.ok;
}

// kind: open(작업 파일) | text(텍스트 파일) | annex(별표) | save(작업 저장) | hwpx(만들 한글 파일). 고르지 않으면 null.
export async function pick(kind, name, dir) {
  if (T) return T.core.invoke('pick', { kind, name: name || null, dir: dir || null });
  const p = window.prompt(kind === 'save' ? '저장할 경로(시험용)' : '파일 경로(시험용)', name || '');
  return p || null;
}

export function onCloseRequested(fn) {
  if (T) T.event.listen('close-requested', fn);
}

export function quit() {
  if (T) T.core.invoke('quit');
}

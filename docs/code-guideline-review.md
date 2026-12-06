# 코드 점검 — 정석(공식 규약)ㆍ가이드라인 어긋난 곳 (2026-12-06)

이 문서는 고칠 곳 목록이다. 2026-12-06에 7절 순서 1~4를 고쳤다(1ㆍ2는 각각 시험 넣음). 나머지는 아직이다.

## 0. 결론

- 큰 틀은 괜찮다.
  - 화면이 받아 온 글을 HTML로 끼워 넣지 않는다.
  - 인터넷에서 받는 글에는 30초 시간 제한과 크기 제한이 있다.
  - 사용 승인 키는 오류 글이나 기록에 남지 않는다.
  - 작업 파일은 안전하게 저장한다(임시 파일에 쓰고 디스크에 확정한 뒤 이름을 바꿈).
  - 맞춤법 모델은 받은 뒤 해시로 확인한다.
- **꼭 고칠 것은 6가지다(아래 1절).** 둘은 실제로 돌려서 확인한 고장이다.
  - 글을 고치면 프로그램이 멈추는 경우
  - 호를 처음 달면 대비표가 틀리는 경우
  - 나머지 넷은 이상한 입력이 들어오면 멈추거나, 파일이 깨지거나, 오류를 숨기는 경우다.
- 그 밖에는 크게 셋이다.
  - 같은 일을 하는 코드가 여러 곳에 따로 있다(중복).
  - 길이 기준(파일 800줄, 함수 50줄)을 넘는다.
  - 공식 글 모양 정리 도구(rustfmt)를 한 번도 돌리지 않았다.

## 기준

- 사용자 규칙:
  - `~/.claude/rules/coding-style.md`, `security.md`, `code-review.md`
  - `~/.claude/CLAUDE.md` §3(단순하게, 주석은 「왜」만)과 §7(언어 공식 규약을 따름)
- 공식 규약: Rust API Guidelines, clippy, rustfmt, Tauri 보안 안내
- 이름 짓기: 사용자 규칙의 camelCase는 JS에만 해당한다. Rust는 공식 규약대로 snake_case가 맞다(§7).
- `&mut self`처럼 Rust에서 흔히 쓰는 변경은 문제로 보지 않았다. 남모르게 입력을 바꾸는 곳만 적었다.

심각도:

- **상**: 고장, 멈춤, 보안 문제, 자료를 잃을 위험
- **중**: 고치기 어렵게 만드는 구조
- **하**: 모양

---

## 1. 꼭 고칠 것 (상)

| # | 무엇이 문제인가 | 어디 | 어떻게 |
|---|---|---|---|
| 1 | 글을 고칠 때 바뀐 낱말 앞뒤를 넓혀 인용하는데, 새 글 쪽 범위를 확인하지 않는다. 그래서 프로그램이 멈출 수 있다. **확인:** 무작위 40만 쌍 중 8,071번 멈췄다. 예: 「시장이 및 시장이 시장이」를 「시장 시장이」로 고칠 때. | `crates/core/src/amend/diff.rs:165-178` (`quote`) | 양쪽 범위를 모두 확인하고(`cs>0 && rs>0`, `ce<a.len() && re<b.len()`), 그 예로 시험을 넣는다. |
| 2 | 항에 호를 처음 달면 대비표가 「<신  설>」 줄 없이 「(생  략)」, 「1.ㆍ2. (현행과 같음)」처럼 잘못 나온다. 대비표 맞춤 검사도 이 경우를 건너뛴다. **확인:** 돌려 보았다. | `crates/core/src/compare.rs:458-468, 493-567` | 「각 호 신설」(`InsertAllHo`) 경우를 따로 처리하고 시험을 넣는다. |
| 3 | 받은 글에 「제1조부터 제4000000000조까지」 같은 범위가 있으면 번호를 하나씩 모두 만든다. 메모리가 바닥나거나 멈춘다. 조례를 받을 때와 다른 시군 조례를 찾을 때마다 이 길을 지난다. | `crates/core/src/import/text.rs:228-233`, `import/cited_by.rs:167`(`+1` 넘침), `check/numbers.rs:90,94` | 범위 상한 상수(예: 1000)를 둔다. 넘으면 양 끝만 남긴다. |
| 4 | 인용한 법령 쪽 화면이 막히거나 모양이 바뀌어도 「그런 법령 없음」으로 처리한다. 사용자에게는 잘못된 「없음」이 보인다. 모듈 첫 주석(「확인 못 함」으로 보인다)과도 어긋난다. | `crates/core/src/import/statute.rs:80,82`, 받는 쪽 `app/src/check_cmds.rs:297-308` | 쪽 모양이 이상하면 오류로 돌려 「확인 못 함」으로 보인다. |
| 5 | 서식 파일 이름을 조례 제목으로 만든다. `/ \ :`만 빼서 Windows에서 금지된 `* ? " < > |`와 끝의 점ㆍ빈칸이 남는다. 확장자를 `rsplit_once('.')`로 떼어 `a.b/c`면 `b/c`가 된다. 같은 이름의 파일이 있으면 묻지 않고 덮어쓴다. 사용자가 고쳐 둔 서식을 잃을 수 있다. | `crates/hwpx/src/ordinance.rs:145,154,161`, 쓰는 곳 `app/src/docs.rs:314-316` | 파일 이름 정리 함수 하나로 금지 글자를 모두 뺀다. `Path::extension()`으로 hwp/hwpx만 받는다. 덮어쓰기 전에 묻는다. |
| 6 | 한글 파일에 글을 쓸 때 `& < > "`만 바꾸고 XML이 허락하지 않는 제어 문자(`\x00-\x1F` 일부)는 그대로 둔다. 붙여 넣은 글에 섞이면 한글 파일이 안 열린다. 출력 자체 검사(`self_check`)도 XML을 읽어 보지 않아 깨진 파일이 그대로 나간다. | `crates/hwpx/src/section.rs:12` (`escape`), `hwpx/src/lib.rs:589` | `escape`에서 그 문자를 뺀다. `self_check`에서 각 XML을 실제로 읽어 본다(roxmltree는 이미 시험용 의존성에 있다). |

## 2. 고치면 좋은 것 (중)

### 2.1 오류 처리 — 멈춤ㆍ숨김

| 무엇 | 어디 | 어떻게 |
|---|---|---|
| 명령 하나가 멈추면 작업 잠금이 「망가진」 상태로 남는다. 그 뒤로는 자동 저장을 포함해 모든 명령이 「작업 상태를 읽지 못했습니다」로 실패한다. 닫을 때도 「바뀐 것 없음」으로 보여 저장하지 않은 작업을 잃을 수 있다. 멈출 수 있는 곳: `session.rs:149,566-569,623`, `ref_cmds.rs:96`, `similar_cmds.rs:86`, `spell_cmds.rs:57,65,79,83`, `docs.rs:273`(`&today[..4]`), `view.rs:486`(`t[..a]`) | `app/src/main.rs:32,83` | `lock().unwrap_or_else(PoisonError::into_inner)`로 바꾼다. 자르기는 `.get(..)`, `expect`는 `Err`로 바꾼다. |
| 날짜가 8바이트이기만 하면 앞 4바이트를 자른다. 작업 파일에 한글이 들어 있으면 멈춘다. | `crates/core/src/addenda.rs:50-51` | 숫자 8자인지 확인한다. |
| 공식 API가 준 별표 파일 이름을 그대로 경로에 쓴다. Windows에서 `..`로 폴더 밖에 쓸 수 있다. 다른 두 곳은 `/ \ :`만 뺀다. | `app/src/session.rs:304,480`, `crates/core/src/import/xml.rs:189,191`, `import/web.rs:187` | 5번과 같은 파일 이름 정리 함수 하나를 세 곳에서 쓴다. |
| 화면 보안 정책이 꺼져 있다(`"csp": null`). 지금은 HTML을 끼워 넣는 곳이 없어 위험이 낮다. | `app/tauri.conf.json:10` | `default-src 'self'; style-src 'self' 'unsafe-inline'` |
| 자동 저장 실패를 조용히 버린다. 디스크가 꽉 차도 사용자가 모른다. | `app/ui/app.js:303` | 실패가 이어지는 동안 알림을 한 번 띄운다. |
| 모든 오류를 「인터넷 안 됨」으로 보인다. 읽지 못한 쪽을 「그 이름의 법령이 없습니다」로 보인다. | `app/src/check_cmds.rs:100,124,137,204,297,308` | 인터넷 오류와 나머지를 나누고, `official::fallback_note`를 붙인다. |
| 목록 쪽 모양이 바뀌면 빈 목록을 돌려준다. 「연혁 없음」, 「찾지 못함」, 「가리키는 조례 없음」으로 잘못 보인다. | `import/revisions.rs:48,78`, `import/web.rs:77`, `import/similar.rs:205`, `import/cited_by.rs:57,73` | 결과 쪽인지(전체 개수 표시나 표 머리가 있는지) 확인하고, 아니면 `ImportError::NotLaw`. |
| 다운로드는 성공했는데 캐시 쓰기만 실패해도 전체를 실패로 처리한다. 받은 글을 잃는다. | `import/api.rs:187` | 받은 글은 돌려주고, 캐시 실패는 경고로만 알린다. |
| 설정 파일이 깨지면 조용히 기본값으로 돌아가고, 다음 저장 때 덮어쓴다. | `app/src/settings.rs:77` | 깨진 파일을 옆에 남기거나 알린다. |
| 글꼴 이름을 escape하지 않고 header.xml에 쓴다. 손으로 고친 설정에 `"`가 들어가면 파일이 깨진다. | `crates/hwpx/src/header.rs:136` | `escape(face)` |
| `\x00` 같은 숫자 문자 참조를 풀지 않는다. 지금 내장 서식에는 없다. | `crates/hwpx/src/section.rs:16` | 숫자 참조를 풀거나, 칸을 채운 문단만 다시 쓴다. |

### 2.2 실제 차이를 만든 중복 (버그)

| 무엇 | 어디 | 어떻게 |
|---|---|---|
| 연결어 목록 두 벌 중 하나에 「과」가 없다. 「「법」 제3조제1항과 제5항」의 제5항을 이 조례 안의 조문으로 읽어, 잘못된 인용 지적과 잘못된 자동 고침이 나온다. | `check/refs.rs:22` vs `check/cites.rs:22` | `JOINERS` 하나로 합친다. |
| 부칙 머리는 `〈 ＜`도 받는데, 머리 뒤를 찾을 때는 `< (`만 본다. 전각 괄호면 같은 줄의 부칙 글이 빠진다. | `import/xml.rs:112` vs `:121-124` | 같은 괄호 집합을 쓴다. |
| 조ㆍ항 줄로 바꾸는 코드가 세 벌이고, 이미 서로 다르다(조 제목 위치). | `amend/quote.rs:7-72`, `amend/replay.rs:905-964`, `textmode.rs:32-85` | 하나로 합친다. |
| 같은 이름의 `law_name`ㆍ`kind_word`가 서로 다르게 동작한다. | `notice.rs:200,205` vs `old_addenda.rs:51,62` | 하나로 합치거나 이름을 나눈다. |

### 2.3 단순 중복 (DRY)

- 인터넷 글 받기:
  - 같은 호출이 9번 있다: `web.rs:282,289,295,304`, `statute.rs:79,81`, `revisions.rs:77`, `similar.rs:204`, `cited_by.rs:73`.
  - 시간ㆍ크기 상수가 두 벌이다: `api.rs:15-16`, `web.rs:18-19`.
  - 고칠 길: `web::get_text` 하나로 합친다.
- 쪽 넘기며 검색하기: `similar.rs:201-213`, `cited_by.rs:70-82`. 검색 주소도 세 곳에서 만든다.
- 별표 종류 판단과 Project 조립: `xml.rs:176-182`과 `web.rs:161-167`, `xml.rs:248-257`과 `web.rs:256-265`.
- 조 번호 꺼내기: `text.rs:87`의 `num()`이 이미 있는데 다시 쓴 곳이 5곳이다. 「(이하 …라 한다)」 검사식은 3벌, 날짜 검사식은 2벌이다.
- 편ㆍ장ㆍ절ㆍ관인지 확인하는 코드가 11곳에 있다. 고칠 길: `Kind::is_place()`.
- 띄어쓰기 줄이기가 7곳에 있다. 이름이 같아도 하는 일이 다르다. `squeeze`는 빈칸을 하나로 줄이기도 하고 아예 지우기도 한다. 고칠 길: `collapse_ws`와 `strip_ws`로 나눈다.
- 조례 이름 고르기(`compose.rs:597`, `replay.rs:24`), 조례 종류를 말로 바꾸기(`compose.rs:56`, `addenda.rs:136`), `Raw {..}` 리터럴 약 15번.
- 날짜 계산이 공고문 모듈에 있는데 부칙ㆍ의안도 쓴다(`notice.rs:115-198`). 고칠 길: `core/src/date.rs`로 옮긴다.
- 한글 파일 쪽:
  - 표 XML이 두 벌이다: `hwpx/src/lib.rs:311-358`, `398-429`.
  - `Para {..}` 리터럴이 약 13번 나온다.
  - 속성 읽기 함수가 세 벌이다: `header.rs:23`, `section.rs:173,181`.
- 앱 쪽 Rust:
  - enum과 문자열을 바꾸는 표를 손으로 써 두었다(`session.rs:92-119`, `view.rs:18-50`, `parts.rs:12-82`, `check_cmds.rs:251-255`). serde로 대신할 수 있고 약 100줄이 준다.
  - 인자 읽기가 7벌이다.
  - 「열린 작업이 없습니다」 글이 약 20번 반복된다.
  - 조 이름 표(`check_cmds::jo_names`와 `view.rs:477-483`)와 앞뒤 12글자 자르기(`spell_cmds.rs:114`와 `view.rs:484`)가 두 벌씩이다.
- 앱 쪽 JS:
  - 날짜 꼴: `home.js:17`과 `docs.js:7`이 서로 다르게 동작한다. `places.js:51`, `docs.js:34`에도 있다.
  - 대화 창을 5번 따로 만든다.
  - 블록 찾기: `editor.js:26`, `result.js:8`.
  - 고칠 길: `dom.js`로 모은다.
- 시험용 Project 만들기가 약 17벌이다. 고칠 길: `Project::new` 하나 또는 시험 도우미 하나. 시험용 `law()`가 4벌인 것도 같다.

### 2.4 길이 — 파일 800줄, 함수 50줄

- 파일:
  - `amend/replay.rs` 1016줄: 실제 프로그램에서는 쓰지 않는다(2.5).
  - `app/src/session.rs` 1000줄
  - `import/text.rs` 839줄: 시험이 약 280줄이다. 나무 짜는 부분(250-502)을 다른 파일로 뺀다.
- 함수(줄 수는 대강):

| 줄 수 | 함수 |
|---|---|
| ~120 | `notice.rs:255 generate`, `session.rs:346 edit` |
| ~110 | `xml.rs:204 read_body`, `compare.rs:303 jo` |
| ~90 | `compare.rs:513 changed_unit`, `compose.rs:594 generate`, `compose.rs:132 bucket_clauses`, `bill.rs:61 generate`, `hwpx/lib.rs:473 fill`(들여쓰기 약 8단) |
| 50~80 | `text.rs:140 classify`, `compose.rs:400 buckets`, `replay.rs:667 insert_under`, `parts.rs:99`, `compose.rs:287 clause`, `numbering.rs:101 branch_numbers`, `replay.rs:392 apply`, `abbr.rs:32 problems`, `self_check`, `changes.rs:181 visit`, `text.rs:352 unit`, `addenda.rs:377 generate`, `hwpx/law.rs:113 fills`, `check_cmds.rs:129 cited_one`, `addenda.rs:279 auto_sentence` |

### 2.5 실제 프로그램이 쓰지 않는 코드

- `amend/replay.rs`, `amend/crosscheck.rs`
  - 문제: 시험만 부른다(공개 모듈인데 앱에서 쓰지 않음).
  - 고칠 길: 둘 중 하나를 고른다. 「서류 검사」에 연결하거나 `#[cfg(test)]`로 내린다.
- `import/api.rs:158 search`, `:191 download`: 부르는 곳이 없다.
- 작은 것:
  - `replay.rs:842-850`의 `let _ = sent`
  - `compose.rs:231`의 늘 거짓인 조건
  - JS: `editor.js:492 blockOf`, `docs.js:2`ㆍ`places.js:2`의 `icon`, `app.js:177 placeholder`

### 2.6 느려질 수 있는 곳

- `textmode.rs:523`: 돌 때마다 짝 표 전체를 복사한다.
- `textmode.rs:593`: 형제마다 ID 집합을 새로 만든다.
- `textmode.rs:434-437`: 이중 반복 안에서 하위 글 전체로 키를 다시 만든다.
- `compare.rs:120-155`: 줄표를 하나 늘릴 때마다 전체 배치를 다시 계산하며 최대 1000번 돈다.
- `history.rs:21`: 되돌리기 기록에 작업 전체 복사본을 끝없이 쌓는다. 상한을 둔다(예: 200).

### 2.7 시험이 없는 곳

다음이 시험되지 않았다.

- 위 상 1ㆍ2
- 이상한 입력
  - 큰 범위
  - 막힌 쪽, 모양이 바뀐 쪽
  - 제어 문자가 든 표 칸과 글꼴 이름
- 앱 쪽
  - 간이 서버의 출처ㆍ경로 검사(`serve.rs`)
  - `view::word_diff`, `cell_para`
  - `check_cmds`의 줄 처리(`jo_lines`, `statute_of`, 「(이하」 떼기)
- 엔진 쪽
  - `amend/quote.rs`
  - `textmode::law_marks`
  - `annex_text::read`, `annex_text::fill`
  - `file::open`이 `files/../x`를 거절하는지

### 2.8 그 밖의 중

- 깨끗한 저장소에서 시험이 깨진다.
  - `hwpx/tests/real_files.rs:101`과 `examples/export_samples.rs:107`이 `notes/` 안의 서식을 읽는다.
  - `notes/`는 커밋하지 않으므로 새로 받은 저장소에서는 `cargo test`가 빨간불이다.
  - 고칠 길: 서식 8개를 `crates/hwpx/tests/fixtures/`로 옮긴다.
- 맞춤법 모델의 `unsafe`
  - 문제: 주석이 「설치할 때 해시를 확인했다」고만 한다. 정작 지켜야 할 조건은 쓰는 동안 그 파일을 지우거나 다시 쓰지 않는 것이다.
  - 고칠 길: `// SAFETY:`로 그 조건을 적는다. 교정기를 띄운 동안에는 지우기ㆍ재설치를 막는다.
  - 위치: `spell/src/bart.rs:173-174`
- `hwpx/ordinance.rs:93-99`는 `b[0]`, `insert(3, …)`처럼 블록 순서 번호에 기댄다. 다른 함수가 블록 순서를 바꾸면 조용히 틀린다.
- 앱 명령은 처리기 8개를 차례로 거친다(`session.rs:202`). 이름이 겹치면 한쪽이 조용히 가려진다. `parts.rs`는 「내 명령 아님」을 `Err(String::new())`로 알린다.

## 3. 작은 것 (하)

- **이름 없는 숫자**
  - `hwpx/lib.rs`: 141, 393216, 1190, 1600/1400, 180/230, 1_900_000_000
  - `section.rs:189`: 42520
  - `spell/corrector.rs:250-258`: 한글 코드 값
  - `replay.rs:356,559-565,777`, `addenda.rs:64-66,339`, `diff.rs:373,405`, `textmode.rs:327`
  - `similar.rs:135,185`(가중치), `web.rs:61,103`, `numbers.rs:24-32`
  - 앱: `docs.rs:103,244`(`&k[8..]`는 `strip_prefix`로), `app.js:48,304,320`, `review.js:374`, `main.rs:67`
- **알기 어려운 이름**
  - `replay.rs:95 struct C`, `compare.rs:48,51 fn t/u`, `docs.rs:27,129 f/v`, `parts.rs:90,94 s/id`
  - `ops.rs:9 type Path`: 표준 `Path`를 가린다. `TreePath`로 바꾼다.
- **주석**
  - 「무엇」만 적은 주석: `hwpx/lib.rs:205,573`, `header.rs:212`
  - 코드와 다른 주석: `main.rs:58`(「묻고 닫기」라고 하지만 묻지 않음), `check_cmds.rs:103`(「한 번만」이라고 하지만 `dedup`은 이웃 중복만 뺌), `places.js:13`(떨어진 주석)
- **관용구**
  - `textmode.rs:420,427`: `format!("{:?}")`를 키로 쓴다.
  - `addenda.rs:347`: `any` 뒤에 `position().unwrap()`을 쓴다.
  - `xml.rs:132-146`: 클로저 안에서 바꾼다.
  - `statute.rs:70`: 같은 검사를 두 번 한다.
  - `corrector.rs:25`: `std::error::Error`를 구현하지 않았다.
  - `create_style`(`hwpx/lib.rs:206-210`): 리터럴을 쓴 뒤 다시 바꾸는 꼼수가 있다.
- **불변**
  - `textmode::law_marks(&mut Doc)`가 받은 문서를 그 자리에서 바꾼다. 새 문서를 돌려주게 한다.
- **작은 위험**
  - `numbering.rs:127`: `u32` 빼기가 0 밑으로 내려갈 수 있다. `saturating_sub`를 쓴다.
  - `annex_text.rs:50`: 임시 파일 이름이 겹칠 수 있다.
  - `install.rs:96-102`: 이름을 바꾸기 전에 `sync_all`을 하지 않는다.
  - `corrector.rs:162`: 126토큰이 넘는 후보를 잘라서 점수를 매긴다.
  - `serve.rs`(시험 서버): 시간 제한이 없고, 본문 크기 제한이 없고, `..\`를 통과시킨다.
  - `editor.js:414`: 조례 이름을 한 글자 칠 때마다 화면 전체를 다시 그린다.

## 4. 한꺼번에 하는 정리

- **rustfmt**: 82개 파일 중 80개, 1,270곳이 공식 모양과 다르다. `cargo fmt` 한 번으로 끝난다. 동작은 그대로이고, 줄 바뀜이 많아 따로 커밋하는 편이 낫다.
- **clippy 경고 9개**:
  - `amend/crosscheck.rs:77`
  - `textmode.rs:192,467,483,493`
  - `compare.rs:714`
  - `textmode_tests.rs:120`
  - `app/src/parts.rs:99`

  `binrw`의 「앞으로 거절될 코드」 경고는 외부 라이브러리 몫이다.

## 5. 깨끗한 곳

- **화면**: `innerHTML`, `eval`이 없다. 글은 모두 글 노드로 넣는다.
- **인터넷**:
  - 30초 시간 제한과 크기 제한이 있다.
  - 주소를 인코딩한다.
  - 검사식은 한 번만 만든다(`LazyLock`).
- **사용 승인 키**:
  - 오류 글, 기록, 캐시 이름에 나오지 않는다.
  - 앱에서는 설정에 넣은 값을 쓴다. `LAW_OC`는 개발 시험에서만 읽는다. 이것은 설계대로다.
- **작업 파일**: 임시 파일에 쓰고 `sync_all` 뒤 이름을 바꾼다. 압축 안 경로를 검사한다.
- **맞춤법 모델 받기**:
  - 판을 고정하고, 크기와 SHA-256을 확인한다.
  - `.part` 파일로 받은 뒤 이름을 바꾸고, 받다 실패하면 지운다.
- **외부 프로그램**: 셸을 거치지 않고 실행한다.
- **오류 없는 파일**: `locate.rs`, `josa.rs`, `label.rs`, `rules.rs`, `status.rs`, `model.rs`, `spell/diff.rs`, `spell/check.rs`

## 6. 확인한 범위

- 네 갈래로 나누어 모든 소스를 끝까지 읽었다: 앱, 개정문ㆍ대비표, 받기ㆍ검사, 한글 파일ㆍ맞춤법ㆍ나머지.
- 따로 확인한 것:
  - 상 1ㆍ2는 별도 시험 크레이트로 실제로 돌려 확인했다.
  - 상 3, 5, 6과 「깨끗한 저장소에서 시험이 깨진다」는 해당 코드를 다시 열어 확인했다.
  - 나머지는 읽어서 판단했다. Windows 경로 문제는 돌려 보지 않았다.
- 시험과 검사 결과:
  - 앱 시험 24개가 통과했다(3개는 인터넷 키가 필요해 건너뜀).
  - rustfmt와 clippy를 직접 돌렸다.
  - `jw_hwp_core::open`이 깨진 별표 파일에서 멈추는지는 확인하지 못했다.

## 7. 고칠 순서 (제안)

1. 상 1~6, 그리고 각각의 시험 — **고침**. 남은 것:
   - 상 4: 법령 첫 화면이 없는 이름인지 막힌 쪽인지는 아직 못 가린다(없는 이름일 때의 실제 쪽을 받아 봐야 함). 본문 조각을 못 읽는 경우만 오류로 바꿈.
   - 상 5: 덮어쓰기 전에 묻는 대신, 내용이 다르면 「이름 (2)」로 쓰고 알린다.
2. 2.1 오류 처리 가운데 작업 잠금, 날짜 자르기, 별표 파일 이름, 2.2 연결어ㆍ괄호 — **고침**
3. `cargo fmt` (따로 커밋) — **고침**
4. 깨끗한 저장소에서 시험이 깨지는 문제(서식 옮기기) — **고침**. 서식 8개를 `crates/hwpx/tests/fixtures/tpl/`로 복사(`notes/` 원본은 둠)
5. 중복ㆍ길이ㆍ죽은 코드 (2.3~2.5): 파일 하나씩 — **고침**(긴 함수는 일부)
   - 고침: 인터넷 받기(`web::get_text`), 편장절관(`Kind::is_place`), 「열린 작업이 없습니다」(`NO_WORK`), 날짜 계산(`date` 모듈), 조 이름표ㆍ앞뒤 12글자(`check_cmds`), 조 번호 읽기(`text::num`), 빈칸 함수 이름, 한글 파일 속성 읽기(`attr_of`), 앱 값 읽기(`arg_str`), 화면 날짜 꼴(`dom.js`), 2.5의 작은 죽은 코드와 `Client::search`ㆍ`download`
   - 그대로 둠(하는 일이 서로 달라 합치면 동작이 바뀜): 「(이하 …라 한다)」ㆍ날짜 검사식, 조례 종류 말(「이 영」과 「령안」), `Kind` 이름표(serde로 바꾸면 화면 값이 바뀜), 쪽 넘기기(멈추는 조건이 다름)
   - 2차 고침(2026-12-06): `Raw::new`ㆍ`Para::new`, 표 XML 한 틀(`tc_xml`ㆍ`tbl_xml`), `web::annex_kind`ㆍ`Project::new`(프로그램 3곳, 시험ㆍ견본 26곳), 대화 창 `dom.js dlg`(8곳)
   - 파일 나누기: `session.rs` → `session/{edit,annex,store}.rs`, `compare.rs` → `compare/{build,dash}.rs`, `hwpx/lib.rs` → `shapes.rs`, `compose.rs` → `compose/clauses.rs`, `text.rs` 시험 → `text/tests.rs`. 800줄 넘는 것은 `replay.rs`만 남음
   - 함수 나누기: `hwpx::fill`(8단 들여쓰기 → 3단), `notice::generate`(7칸 튜플 → `Who`), `compare build::jo`(209줄 → 5개), `compose::generate`(151줄 → 4개)
   - 그대로 둔 결정: `replay`ㆍ`crosscheck`는 시험에서 개정문을 현행에 되적용해 맞는지 보는 검사 도구로 둔다(프로그램에 붙이지 않고 지우지도 않음. 실제 앱 파일에는 들어가지 않음)
   - 남음: 50줄 넘는 함수 약 50개. 큰 것은 명령 나눔표(`session/edit.rs edit`ㆍ`parts::edit`ㆍ`docs::fields` 목록)와 `compare build::changed_unit`(148줄), `bill::generate`(112줄), `text::classify`(103줄)
6. 하 — **일부 고침**
   - 고침: 작은 위험 5(`saturating_sub`, `sync_all`, 임시 파일 이름, 시험 서버 시간ㆍ크기ㆍ`..\`, `strip_prefix`), 이름(`t/u`, `TreePath`, `f/v`, `s/id`), 코드와 다른 주석 3(인용 법령 중복은 떨어져 있어도 뺌), 관용구(`any`+`position`, `{:?}` 키, `Error` 구현), `law_marks`가 새 문서를 돌려줌(시험 추가), 한글 파일 쪽 이름 없는 숫자, clippy 경고 0(외부 `binrw`만), 2.8의 `SAFETY` 주석ㆍ블록 순서 번호ㆍ`parts`의 빈 오류 글, 조례 이름 칸 한 글자마다 다시 그리기
   - 남음: 엔진ㆍ앱의 나머지 이름 없는 숫자(`corrector.rs` 한글 코드값, `addenda`ㆍ`diff`ㆍ`textmode`ㆍ`similar`ㆍ`web`ㆍ`numbers`, JS), 「무엇」만 적은 주석, `create_style` 꼼수, `xml.rs` 클로저 안 바꾸기, `statute.rs` 같은 검사 두 번, `corrector.rs` 126토큰 자르기, 앱 명령 처리기 이름 겹침 검사(2.8)

//! 「다음과 같이」 뒤에 붙는 새 조문. `docs/amendment-rules.md` 6.5절.

use super::{Ctx, dropped};
use crate::label::label;
use crate::model::{Kind, Node};

fn head(ctx: &Ctx, n: &Node) -> String {
    ctx.num
        .get(&n.id)
        .map(|&x| label(&n.kind, x))
        .unwrap_or_else(|| label(&n.kind, n.number.unwrap_or_default()))
}

fn join(a: String, b: &str) -> String {
    match (a.is_empty(), b.is_empty()) {
        (true, _) => b.to_string(),
        (_, true) => a,
        _ => format!("{a} {b}"),
    }
}

fn body_of(n: &Node) -> &str {
    if n.deleted { "삭제" } else { &n.text }
}

/// 인용에 쓰는 딸린 줄(번호를 받지 못한 삭제 자리는 뺀다).
fn kids<'n>(ctx: &Ctx, n: &'n Node) -> Vec<&'n Node> {
    n.children.iter().filter(|c| !dropped(ctx, c)).collect()
}

fn lines_of(ctx: &Ctx, n: &Node, out: &mut Vec<String>) {
    match n.kind {
        Kind::Jo => {
            let mut h = head(ctx, n);
            if let Some(t) = &n.title {
                h.push_str(&format!("({t})"));
            }
            let children = kids(ctx, n);
            let hangs = children.iter().filter(|c| c.kind == Kind::Hang).count();
            if n.deleted {
                out.push(join(h, "삭제"));
                return;
            }
            let mut first = true;
            for c in children {
                if first && c.kind == Kind::Hang {
                    // 항이 하나면 ① 없이 조 머리 뒤에 바로, 여럿이면 「제3조(…) ① …」
                    let text = if hangs == 1 {
                        body_of(c).to_string()
                    } else {
                        join(head(ctx, c), body_of(c))
                    };
                    out.push(join(h.clone(), &text));
                    for g in kids(ctx, c) {
                        lines_of(ctx, g, out);
                    }
                    first = false;
                } else {
                    lines_of(ctx, c, out);
                }
            }
            if first {
                out.push(h);
            }
        }
        Kind::Pyeon | Kind::Jang | Kind::Jeol | Kind::Gwan => {
            out.push(join(
                head(ctx, n),
                n.title
                    .as_deref()
                    .unwrap_or(if n.deleted { "삭제" } else { "" }),
            ));
            for c in kids(ctx, n) {
                lines_of(ctx, c, out);
            }
        }
        _ => {
            out.push(join(head(ctx, n), body_of(n)));
            for c in kids(ctx, n) {
                lines_of(ctx, c, out);
            }
        }
    }
}

/// 노드 하나(딸린 줄 포함)를 개정안 번호로 쓴다.
pub(crate) fn render(ctx: &Ctx, n: &Node) -> Vec<String> {
    let mut out = Vec::new();
    lines_of(ctx, n, &mut out);
    out
}

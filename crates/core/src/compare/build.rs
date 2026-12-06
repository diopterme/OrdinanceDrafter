//! 변경 목록 → 대비표 행.

use super::*;

pub(super) struct Builder<'c, 'a> {
    pub(super) ctx: &'c Ctx<'a>,
    pub(super) items: HashMap<NodeId, Vec<ItemKind>>,
    /// 일괄 변경으로 바뀐 노드의 인용 쌍.
    pub(super) bulk: HashMap<NodeId, Vec<Rep>>,
    pub(super) rows: Vec<Row>,
    /// 현행 글 안 차례(앞에서부터).
    pub(super) cur_order: HashMap<NodeId, usize>,
}

impl Builder<'_, '_> {
    pub(super) fn has(&self, id: NodeId, f: impl Fn(&ItemKind) -> bool) -> bool {
        self.items.get(&id).is_some_and(|v| v.iter().any(f))
    }

    fn cur_label(&self, n: &Node) -> String {
        n.number.map(|x| label(&n.kind, x)).unwrap_or_default()
    }

    fn rev_label(&self, n: &Node) -> String {
        self.ctx
            .num
            .get(&n.id)
            .map(|&x| label(&n.kind, x))
            .unwrap_or_default()
    }

    fn cur_node(&self, id: NodeId) -> Option<&Node> {
        self.ctx
            .cur
            .get(&id)
            .map(|e| e.node)
            .filter(|_| !self.ctx.is_new(id))
    }

    /// 조 머리 「제3조(점검) 」. 번호·제목이 바뀌면 그 부분 밑줄.
    fn head(&self, jo: &Node, revised: bool) -> Vec<Span> {
        let cur = self.cur_node(jo.id);
        let n = if revised { jo } else { cur.unwrap_or(jo) };
        let num = if revised {
            self.rev_label(jo)
        } else {
            self.cur_label(n)
        };
        let renum = self.ctx.renumbered(jo.id);
        let title_changed = cur.is_some_and(|c| c.title != jo.title);
        let mut out = vec![if renum { underline(num) } else { plain(num) }];
        if let Some(title) = &n.title {
            push(&mut out, plain("("));
            push(
                &mut out,
                if title_changed {
                    underline(title.clone())
                } else {
                    plain(title.clone())
                },
            );
            push(&mut out, plain(")"));
        }
        push(&mut out, plain(" "));
        out
    }

    /// 한 줄(번호 + 글) 전체를 같은 모양으로.
    fn line(&self, n: &Node, revised: bool, under: bool, hide_num: bool) -> Vec<Span> {
        let num = if hide_num {
            String::new()
        } else if revised {
            self.rev_label(n)
        } else {
            self.cur_label(n)
        };
        let body = if n.deleted {
            ALREADY_DELETED.to_string()
        } else {
            n.text.clone()
        };
        let s = [num, body]
            .into_iter()
            .filter(|x| !x.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        vec![if under { underline(s) } else { plain(s) }]
    }

    /// 노드와 딸린 줄 전체(전부 고침·신설·삭제 행).
    fn whole(&self, n: &Node, revised: bool, hide_first_num: bool) -> Vec<Para> {
        let mut out = vec![Para {
            spans: self.line(n, revised, true, hide_first_num),
        }];
        // 개정안 쪽은 개정문 인용과 같게: 전부 고친 조 안의 삭제 자리는 없앤다.
        for c in n
            .children
            .iter()
            .filter(|c| !(revised && crate::amend::dropped(self.ctx, c)))
        {
            out.extend(self.whole(c, revised, false));
        }
        out
    }

    fn pair(&mut self, current: Vec<Para>, revised: Vec<Para>, node_ids: Vec<NodeId>) {
        self.rows.push(Row::Pair {
            current,
            revised,
            node_ids,
        });
    }

    pub(super) fn jo(&mut self, jo: &Node) {
        if self.whole_jo(jo) {
            return;
        }
        // 항·호마다 한 행
        let units = self.units(jo);
        // 딸린 줄 없이 번호만 바뀐 조(받은 원문의 「제8조의3 [제23조의4로 이동 …]」): 머리만 한 행.
        if units.is_empty() {
            return self.pair(
                vec![Para {
                    spans: self.head(jo, false),
                }],
                vec![Para {
                    spans: self.head(jo, true),
                }],
                vec![jo.id],
            );
        }
        let mut first = true;
        let mut i = 0;
        while i < units.len() {
            let u0 = units[i];
            let changed = self.unit_changed(u0);
            let already_deleted = self.cur_node(u0.id).is_some_and(|c| c.deleted) && u0.deleted;
            i = if self.new_under_all_ho(u0) {
                self.new_ho_row(&units, i)
            } else if changed || already_deleted {
                self.changed_row(jo, u0, first);
                i + 1
            } else if self.leads_changed_ho(u0) {
                self.lead_row(jo, u0, first);
                i + 1
            } else {
                self.same_rows(jo, &units, i, first)
            };
            first = false;
        }
    }

    /// 조째 넣기ㆍ지우기ㆍ전부 고침ㆍ지운 조 번호만 바뀜: 조 하나가 한 행. 그랬으면 true.
    fn whole_jo(&mut self, jo: &Node) -> bool {
        let id = jo.id;
        let cur = self.cur_node(id);
        let head_c = |b: &Self| b.head(jo, false);
        if self.has(id, |k| matches!(k, ItemKind::Insert)) {
            let mut rev = self.whole(jo, true, false);
            self.attach_head(&mut rev, jo, true, true);
            self.pair(
                vec![Para {
                    spans: vec![underline(NEW)],
                }],
                rev,
                vec![id],
            );
            return true;
        }
        if self.has(id, |k| matches!(k, ItemKind::Delete)) {
            let c = cur.unwrap();
            let mut curp = self.whole(c, false, false);
            self.attach_head(&mut curp, c, false, true);
            self.pair(
                curp,
                vec![Para {
                    spans: vec![underline(DELETED)],
                }],
                vec![id],
            );
            return true;
        }
        if self.has(id, |k| matches!(k, ItemKind::Full)) {
            let c = cur.unwrap();
            let mut curp = self.whole(c, false, false);
            self.attach_head(&mut curp, c, false, true);
            let mut rev = self.whole(jo, true, false);
            self.attach_head(&mut rev, jo, true, true);
            self.pair(curp, rev, vec![id]);
            return true;
        }
        // 이미 삭제된 조가 뒤 번호 밀기로 번호만 바뀜: 「제24조 삭  제」 / 「제25조 삭  제」(번호 밑줄).
        if jo.deleted && cur.is_some_and(|c| c.deleted) {
            let mut c = head_c(self);
            push(&mut c, plain(ALREADY_DELETED));
            let mut r = self.head(jo, true);
            push(&mut r, plain(ALREADY_DELETED));
            self.pair(vec![Para { spans: c }], vec![Para { spans: r }], vec![id]);
            return true;
        }
        false
    }

    /// 항에 처음 단 각 호(「각 호를 신설」)는 따로 적힌 고침이 없다: 한 행에 「<신  설>」로. 다음 차례를 돌려준다.
    fn new_ho_row(&mut self, units: &[&Node], i: usize) -> usize {
        let mut j = i;
        while j + 1 < units.len() && self.new_under_all_ho(units[j + 1]) {
            j += 1;
        }
        let group = &units[i..=j];
        let rev = group
            .iter()
            .flat_map(|n| self.whole(n, true, false))
            .collect();
        self.pair(
            vec![Para {
                spans: vec![underline(NEW)],
            }],
            rev,
            group.iter().map(|n| n.id).collect(),
        );
        j + 1
    }

    /// 바뀐 항ㆍ호(또는 이미 지운 줄) 한 행.
    fn changed_row(&mut self, jo: &Node, u0: &Node, first: bool) {
        let head_c = |b: &Self| b.head(jo, false);
        let changed = self.unit_changed(u0);
        let already_deleted = self.cur_node(u0.id).is_some_and(|c| c.deleted) && u0.deleted;
        let (mut c, mut r, ids) = if already_deleted && !changed {
            let c = self.cur_node(u0.id).unwrap();
            (
                vec![Para {
                    spans: self.line(c, false, false, false),
                }],
                vec![],
                vec![u0.id],
            )
        } else {
            let heads = if first {
                (text_of(&head_c(self)), text_of(&self.head(jo, true)))
            } else {
                Default::default()
            };
            self.changed_unit(jo, u0, &heads)
        };
        if first {
            self.head_into(&mut c, head_c(self));
            if !r.is_empty() {
                self.head_into(&mut r, self.head(jo, true));
            }
        }
        self.pair(c, r, ids);
    }

    fn lead_row(&mut self, jo: &Node, u0: &Node, first: bool) {
        let head_c = |b: &Self| b.head(jo, false);
        // 아래 호만 바뀐 항: 앞뒤 뜻이 보이게 첫 문장(각 호 외의 부분)을 다 적는다(기존 법령안편집기와 같음).
        let c0 = self.cur_node(u0.id).unwrap_or(u0);
        let hide = self.ctx.hidden_hang_cur(jo.id);
        let num_c = if hide {
            String::new()
        } else {
            self.cur_label(c0)
        };
        let num_r = if hide {
            String::new()
        } else {
            self.rev_label(u0)
        };
        let hc = if first {
            text_of(&head_c(self))
        } else {
            String::new()
        };
        let hr = if first {
            text_of(&self.head(jo, true))
        } else {
            String::new()
        };
        let lead = |n: &str| {
            if n.is_empty() {
                String::new()
            } else {
                format!("{n} ")
            }
        };
        let mut rs = vec![plain(lead(&num_r))];
        for s in Dasher::revised(
            &format!("{hc}{}", lead(&num_c)),
            &format!("{hr}{}", lead(&num_r)),
            &c0.text,
            &u0.text,
        ) {
            push(&mut rs, s);
        }
        let mut c = vec![Para {
            spans: vec![plain(format!("{}{}", lead(&num_c), c0.text))],
        }];
        let mut r = vec![Para { spans: rs }];
        if first {
            self.head_into(&mut c, head_c(self));
            self.head_into(&mut r, self.head(jo, true));
        }
        self.pair(c, r, vec![u0.id]);
    }

    /// 다음 차례를 돌려준다.
    fn same_rows(&mut self, jo: &Node, units: &[&Node], i: usize, first: bool) -> usize {
        let head_c = |b: &Self| b.head(jo, false);
        let u0 = units[i];
        // 이웃한 그대로 줄을 한 행으로
        let mut j = i;
        while j + 1 < units.len()
            && !self.unit_changed(units[j + 1])
            && !self.leads_changed_ho(units[j + 1])
            && units[j + 1].kind == u0.kind
            && !(self.cur_node(units[j + 1].id).is_some_and(|c| c.deleted) && units[j + 1].deleted)
        {
            j += 1;
        }
        let group = &units[i..=j];
        let hidden = self.ctx.hidden_hang_cur(jo.id) && u0.kind == Kind::Hang;
        let nums_c = if hidden {
            String::new()
        } else {
            self.nums(group, false)
        };
        let nums_r = if hidden {
            String::new()
        } else {
            self.nums(group, true)
        };
        let mut c = vec![Para {
            spans: vec![plain(
                [nums_c, OMITTED.into()]
                    .into_iter()
                    .filter(|x| !x.is_empty())
                    .collect::<Vec<_>>()
                    .join(" "),
            )],
        }];
        let mut r = vec![Para {
            spans: vec![plain(
                [nums_r, SAME.into()]
                    .into_iter()
                    .filter(|x| !x.is_empty())
                    .collect::<Vec<_>>()
                    .join(" "),
            )],
        }];
        if first {
            self.head_into(&mut c, head_c(self));
            self.head_into(&mut r, self.head(jo, true));
        }
        self.pair(c, r, group.iter().map(|n| n.id).collect());
        j + 1
    }

    /// 장ㆍ절 제목 행: 「제2장 _지방보조금관리위원회_」 / 「제2장 _지방보조금등관리위원회_」.
    pub(super) fn place_title(&mut self, n: &Node) {
        let Some(c) = self.cur_node(n.id) else { return };
        let side = |x: &Node| Para {
            spans: vec![
                plain(format!("{} ", self.cur_label(c))),
                underline(x.title.clone().unwrap_or_default()),
            ],
        };
        let (cp, rp) = (side(c), side(n));
        self.pair(vec![cp], vec![rp], vec![n.id]);
    }

    fn head_into(&self, paras: &mut [Para], head: Vec<Span>) {
        if let Some(p) = paras.first_mut() {
            let mut spans = head;
            for s in p.spans.drain(..) {
                push(&mut spans, s);
            }
            p.spans = spans;
        }
    }

    /// 조째 행: 조 머리를 첫 줄 앞에 붙이고 숨은 ①을 뺀다.
    fn attach_head(&self, paras: &mut Vec<Para>, jo: &Node, revised: bool, under: bool) {
        let num = if revised {
            self.rev_label(jo)
        } else {
            self.cur_label(jo)
        };
        let title = jo
            .title
            .as_ref()
            .map(|x| format!("({x})"))
            .unwrap_or_default();
        let head = format!("{num}{title}");
        // 첫 줄은 조 자신(빈 글) → 지우고 다음 줄(첫 항) 앞에 머리를 붙인다.
        if !paras.is_empty() {
            paras.remove(0);
        }
        // 개정안 칸은 인용과 같게 빠지는 삭제 자리를 세지 않는다(「② 삭제」가 빠지면 남은 ①은 숨은 항).
        let hangs = jo
            .children
            .iter()
            .filter(|c| c.kind == Kind::Hang && !(revised && crate::amend::dropped(self.ctx, c)))
            .count();
        if jo.deleted || paras.is_empty() {
            paras.insert(
                0,
                Para {
                    spans: vec![if under {
                        underline(format!("{head} 삭제"))
                    } else {
                        plain(head)
                    }],
                },
            );
            return;
        }
        let first = &mut paras[0];
        let mut text = match first.spans.first() {
            Some(Span::Underline(s)) | Some(Span::Text(s)) => s.clone(),
            _ => String::new(),
        };
        if hangs == 1 {
            // 「① 」 떼기
            let lab = jo
                .children
                .iter()
                .find(|c| c.kind == Kind::Hang)
                .map(|h| {
                    if revised {
                        self.rev_label(h)
                    } else {
                        self.cur_label(h)
                    }
                })
                .unwrap_or_default();
            text = text
                .strip_prefix(&lab)
                .map(|x| x.trim_start().to_string())
                .unwrap_or(text);
        }
        first.spans = vec![if under {
            underline(format!("{head} {text}"))
        } else {
            plain(format!("{head} {text}"))
        }];
    }

    /// 조 안의 줄 단위: 항, 그리고 항 아래 호.
    fn units<'n>(&self, jo: &'n Node) -> Vec<&'n Node> {
        let mut out = Vec::new();
        for h in self.in_cur_order(
            jo.children
                .iter()
                .filter(|c| c.kind == Kind::Hang)
                .collect(),
        ) {
            out.push(h);
            let whole = self.has(h.id, |k| {
                matches!(k, ItemKind::Full | ItemKind::Insert | ItemKind::Delete)
            });
            if !whole {
                out.extend(
                    self.in_cur_order(h.children.iter().filter(|c| c.kind == Kind::Ho).collect()),
                );
            }
        }
        out
    }

    /// 옮긴 조ㆍ항ㆍ호는 현행 자리에 둔다(기존 법령안편집기와 같음). 새 줄은 개정안에서 바로 앞 줄 뒤에.
    pub(super) fn in_cur_order<'n>(&self, nodes: Vec<&'n Node>) -> Vec<&'n Node> {
        let mut last = (0, 0);
        let mut keyed: Vec<((usize, usize), &'n Node)> = nodes
            .into_iter()
            .map(|n| {
                let k = match self.cur_order.get(&n.id).filter(|_| !self.ctx.is_new(n.id)) {
                    Some(&i) => (i + 1, 0),
                    None => (last.0, last.1 + 1),
                };
                last = k;
                (k, n)
            })
            .collect();
        keyed.sort_by_key(|x| x.0);
        keyed.into_iter().map(|x| x.1).collect()
    }

    fn new_under_all_ho(&self, n: &Node) -> bool {
        n.kind == Kind::Ho && self.ctx.is_new(n.id) && !self.items.contains_key(&n.id)
    }

    /// 글은 그대로인데 아래 호가 바뀐 항.
    fn leads_changed_ho(&self, n: &Node) -> bool {
        n.kind == Kind::Hang
            && !n.text.is_empty()
            && n.children
                .iter()
                .any(|c| c.kind == Kind::Ho && self.unit_changed(c))
    }

    fn unit_changed(&self, n: &Node) -> bool {
        let mut changed = self.items.contains_key(&n.id) || self.bulk.contains_key(&n.id);
        if n.kind == Kind::Ho {
            crate::model::walk(&n.children, &mut |d, _| {
                changed |= self.items.contains_key(&d.id) || self.bulk.contains_key(&d.id)
            });
        }
        changed
    }

    /// 묶음 번호: 「②」, 「②ㆍ③」, 「② ∼ ⑤」.
    fn nums(&self, group: &[&Node], revised: bool) -> String {
        let l = |n: &Node| {
            if revised {
                self.rev_label(n)
            } else {
                self.cur_label(n)
            }
        };
        match group {
            [one] => l(one),
            [a, b] => format!("{}{DOT}{}", l(a), l(b)),
            [a, .., z] => format!("{} ∼ {}", l(a), l(z)),
            [] => String::new(),
        }
    }

    /// `heads`: 첫 행이면 두 칸 앞에 붙을 조 머리 글(줄표 자리 셈에 넣는다).
    fn changed_unit(
        &self,
        jo: &Node,
        n: &Node,
        heads: &(String, String),
    ) -> (Vec<Para>, Vec<Para>, Vec<NodeId>) {
        let id = n.id;
        let cur = self.cur_node(id);
        let hide = n.kind == Kind::Hang && self.ctx.hidden_hang_rev(jo.id);
        let hide_c = n.kind == Kind::Hang && self.ctx.hidden_hang_cur(jo.id);
        let kinds = self.items.get(&id).cloned().unwrap_or_default();
        if kinds.iter().any(|k| matches!(k, ItemKind::Insert)) {
            return (
                vec![Para {
                    spans: vec![underline(NEW)],
                }],
                self.whole(n, true, hide),
                vec![id],
            );
        }
        if kinds.iter().any(|k| matches!(k, ItemKind::Delete)) {
            let c = cur.unwrap();
            return (
                self.whole(c, false, hide_c),
                vec![Para {
                    spans: vec![underline(DELETED)],
                }],
                vec![id],
            );
        }
        if kinds.iter().any(|k| matches!(k, ItemKind::Full)) {
            return (
                self.whole(cur.unwrap(), false, hide_c),
                self.whole(n, true, hide),
                vec![id],
            );
        }
        let c = cur.unwrap();
        let renum = self.ctx.renumbered(id);
        let num_c = if hide_c {
            String::new()
        } else {
            self.cur_label(c)
        };
        let num_r = if hide {
            String::new()
        } else {
            self.rev_label(n)
        };
        let num_span = |s: String, under: bool| if under { underline(s) } else { plain(s) };
        // 숨은 ①이 번호를 얻음(제목 외의 부분을 제1항으로)
        let first_hang = n.kind == Kind::Hang && hide_c && !hide;
        let mut reps: Vec<Rep> = self.bulk.get(&id).cloned().unwrap_or_default();
        let mut tail = None;
        for k in &kinds {
            match k {
                ItemKind::Replace { reps: r, .. } => reps.extend(r.iter().cloned()),
                ItemKind::AddTail { part, tail: x } => tail = Some((*part, x.clone())),
                _ => {}
            }
        }
        let mut cs = Vec::new();
        let mut rs = Vec::new();
        if !num_c.is_empty() {
            cs.push(num_span(num_c.clone(), renum));
            push(&mut cs, plain(" "));
        }
        if !num_r.is_empty() {
            rs.push(num_span(num_r.clone(), renum || first_hang));
            push(&mut rs, plain(" "));
        }
        if reps.is_empty() && tail.is_none() {
            // 번호만 바뀜
            cs.push(plain(OMITTED));
            let same = if first_hang {
                "(현행 제목 외의 부분과 같음)".to_string()
            } else if renum {
                let old = crate::amend::locate::comp_str(&crate::amend::locate::Comp::new(
                    n.kind.clone(),
                    c.number.unwrap_or_default(),
                ));
                let j = crate::amend::josa::gwa(&old).unwrap_or("과");
                format!("(현행 {old}{j} 같음)")
            } else {
                SAME.to_string()
            };
            rs.push(plain(same));
        } else {
            let marked_c = mark(&c.text, &reps, false);
            let prefix_c = format!("{}{}", heads.0, text_of(&cs));
            for s in underlined(&marked_c) {
                push(&mut cs, s);
            }
            let rev_base = match &tail {
                Some((_, x)) => n
                    .text
                    .trim_end()
                    .strip_suffix(x.as_str())
                    .unwrap_or(&n.text)
                    .trim_end()
                    .to_string(),
                None => n.text.clone(),
            };
            let marked = if reps.is_empty() {
                rev_base.clone()
            } else {
                mark(&c.text, &reps, true)
            };
            for s in Dasher::revised(
                &prefix_c,
                &format!("{}{}", heads.1, text_of(&rs)),
                &marked_c,
                &marked,
            ) {
                push(&mut rs, s);
            }
            if let Some((part, x)) = tail {
                push(&mut cs, plain(" "));
                push(
                    &mut cs,
                    underline(if part == crate::amend::diff::Part::Proviso {
                        PROVISO_NEW
                    } else {
                        BACK_NEW
                    }),
                );
                push(&mut rs, plain(" "));
                push(&mut rs, underline(x));
            }
        }
        let mut cp = vec![Para { spans: cs }];
        let mut rp = vec![Para { spans: rs }];
        // 호 행 안의 목 줄
        if n.kind == Kind::Ho {
            for m in &n.children {
                let ch = self.items.contains_key(&m.id);
                if let Some(cm) = self.cur_node(m.id) {
                    cp.push(Para {
                        spans: self.line(cm, false, ch, false),
                    });
                }
                rp.push(Para {
                    spans: self.line(m, true, ch, false),
                });
            }
        }
        (cp, rp, vec![id])
    }
}

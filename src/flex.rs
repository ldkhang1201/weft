use crate::boxtree::*;
use crate::layout::*;
use crate::style::*;
use crate::values::Len;

struct It {
    i: usize,
    hyp: i32,
    min: i32,
    soft: i32,
    max: i32,
    mh: i32,
    grow: f32,
    shrink: f32,
    size: i32,
    frozen: bool,
}

fn take(b: &mut LBox) -> Vec<LBox> {
    match std::mem::replace(&mut b.content, Content::None) {
        Content::Blocks(v) => v,
        _ => Vec::new(),
    }
}

fn is_column(st: &Style) -> bool {
    matches!(st.flex_dir, FlexDir::Column | FlexDir::ColumnReverse)
}

fn order_of(kids: &[LBox], st: &Style) -> Vec<usize> {
    let mut order: Vec<usize> = (0..kids.len()).filter(|&i| !kids[i].ph_only).collect();
    order.sort_by_key(|&i| kids[i].style.order);
    if matches!(st.flex_dir, FlexDir::RowReverse | FlexDir::ColumnReverse) {
        order.reverse();
    }
    order
}

fn resolve(line: &mut [It], cw: i32, gap: i32) {
    let n = line.len() as i32;
    let avail = cw - gap * (n - 1).max(0) - line.iter().map(|i| i.mh).sum::<i32>();
    let total: i32 = line.iter().map(|i| i.hyp).sum();
    let growing = avail > total;
    for it in line.iter_mut() {
        it.size = it.hyp;
        it.frozen = false;
    }
    for _ in 0..8 {
        let used: i32 = line.iter().map(|i| if i.frozen { i.size } else { i.hyp }).sum();
        let free = avail - used;
        let fsum: f32 = line
            .iter()
            .filter(|i| !i.frozen)
            .map(|i| if growing { i.grow } else { i.shrink * i.hyp as f32 })
            .sum();
        if free == 0 || fsum <= 0.0 || growing != (free > 0) {
            break;
        }
        let mut acc = 0f32;
        let mut prev = 0i32;
        let mut clamped = false;
        for it in line.iter_mut().filter(|i| !i.frozen) {
            let f = if growing { it.grow } else { it.shrink * it.hyp as f32 };
            acc += free as f32 * f / fsum;
            let share = acc.round() as i32 - prev;
            prev += share;
            let mut s = it.hyp + share;
            if s < it.min {
                s = it.min;
                it.frozen = true;
                clamped = true;
            } else if s > it.max {
                s = it.max;
                it.frozen = true;
                clamped = true;
            }
            it.size = s;
        }
        if !clamped {
            break;
        }
    }
    for it in line.iter_mut() {
        it.size = it.size.max(it.min).max(0);
    }
    let over = line.iter().map(|i| i.size).sum::<i32>() - avail;
    if over > 0 {
        let room: i32 = line.iter().map(|i| (i.size - i.min.min(i.soft)).max(0)).sum();
        if room > 0 {
            let cut = over.min(room);
            let mut acc = 0f32;
            let mut prev = 0;
            for it in line.iter_mut() {
                let r = (it.size - it.min.min(it.soft)).max(0);
                acc += cut as f32 * r as f32 / room as f32;
                let share = (acc.round() as i32 - prev).min(r);
                prev += share;
                it.size -= share;
            }
        }
    }
}

fn measure(kids: &mut [LBox], order: &[usize], cw: i32, cx: &mut Cx) -> Vec<It> {
    let base = Some(cw as f32 * CW);
    let mut its: Vec<It> = Vec::new();
    for &i in order {
        let k = &mut kids[i];
        let (imin, imax) = intrinsic(k, cx);
        resolve_edges(k, cw);
        let extra = if k.style.border_box { 0 } else { hpb(k) };
        let sw = spec_w(k, cw);
        let basis = match &k.style.basis {
            Len::Auto => sw.unwrap_or(imax),
            Len::Content => imax,
            l => l.px(base).map(|px| hx(px) + extra).unwrap_or(imax),
        };
        let hyp = clamp_w(k, basis, cw).max(hpb(k));
        let min = match k.style.min_width.px(base) {
            Some(px) => hx(px) + extra,
            None => {
                if k.style.overflow_x != Overflow::Visible {
                    hpb(k)
                } else {
                    imin.min(sw.unwrap_or(i32::MAX))
                }
            }
        };
        let max = k.style.max_width.px(base).map(|px| hx(px) + extra).unwrap_or(i32::MAX).max(min);
        its.push(It {
            i,
            hyp,
            min,
            soft: hpb(k) + 16,
            max,
            mh: k.m[1] + k.m[3],
            grow: k.style.grow.max(0.0),
            shrink: k.style.shrink.max(0.0),
            size: hyp,
            frozen: false,
        });
    }
    its
}

fn row(kids: &mut [LBox], order: &[usize], st: &Style, cw: i32, inner_h: Option<i32>, offx: i32, offy: i32, cx: &mut Cx) -> i32 {
    let base = Some(cw as f32 * CW);
    let mut gap_c = hx(st.gap[1].px(base).unwrap_or(0.0)).max(0);
    let gap_r = vsp(st.gap[0].px(None).unwrap_or(0.0)).max(0);
    let mut its = measure(kids, order, cw, cx);
    if !st.flex_wrap && !its.is_empty() {
        let n = its.len() as i32;
        let floor: i32 = its.iter().map(|i| i.min.min(i.soft) + i.mh).sum::<i32>() + gap_c * (n - 1);
        if floor > cw {
            for &i in order {
                kids[i].squeeze = true;
                kids[i].iw = None;
            }
            gap_c = gap_c.min(1);
            its = measure(kids, order, cw, cx);
        }
    }
    let mut wrap = st.flex_wrap;
    if !wrap && its.len() > 1 {
        let n = its.len() as i32;
        let floor: i32 = its.iter().map(|i| i.min.min(i.soft) + i.mh).sum::<i32>() + gap_c * (n - 1);
        wrap = floor > cw;
    }
    let mut lines: Vec<(usize, usize)> = Vec::new();
    if wrap {
        let mut start = 0;
        let mut acc = 0;
        for (n, it) in its.iter().enumerate() {
            let need = it.hyp.max(it.min) + it.mh;
            if n > start && acc + gap_c + need > cw {
                lines.push((start, n));
                start = n;
                acc = need;
            } else {
                acc += need + if n > start { gap_c } else { 0 };
            }
        }
        if start < its.len() {
            lines.push((start, its.len()));
        }
    } else if !its.is_empty() {
        lines.push((0, its.len()));
    }
    let single = lines.len() == 1;
    let mut y = 0;
    for (li, &(s, e)) in lines.iter().enumerate() {
        let line = &mut its[s..e];
        let n = line.len() as i32;
        let need: i32 = line.iter().map(|i| i.min + i.mh).sum::<i32>() + gap_c * (n - 1).max(0);
        if need > cw {
            for it in line.iter_mut() {
                it.min = it.min.min(it.soft);
            }
        }
        resolve(line, cw, gap_c);
        let used: i32 = line.iter().map(|i| i.size + i.mh).sum::<i32>() + gap_c * (n - 1).max(0);
        let free = (cw - used).max(0);
        let autos: i32 = line
            .iter()
            .map(|it| {
                let k = &kids[it.i];
                k.style.margin[3].is_auto() as i32 + k.style.margin[1].is_auto() as i32
            })
            .sum();
        let (mut x, between) = if autos > 0 || free == 0 {
            (0, 0)
        } else {
            match st.justify {
                Justify::Start => (0, 0),
                Justify::Center => (free / 2, 0),
                Justify::End => (free, 0),
                Justify::Between => (0, if n > 1 { free / (n - 1) } else { 0 }),
                Justify::Around => (free / (n * 2), free / n),
                Justify::Evenly => (free / (n + 1), free / (n + 1)),
            }
        };
        let auto_share = if autos > 0 { free / autos } else { 0 };
        let mut lh = 0;
        for it in line.iter() {
            let k = &mut kids[it.i];
            layout_box(k, cw, inner_h, Some(it.size), Pos::default(), cx);
            lh = lh.max(k.h + k.m[0] + k.m[2]);
        }
        if single {
            if let Some(ih) = inner_h {
                lh = lh.max(ih);
            }
        }
        for it in line.iter() {
            let k = &mut kids[it.i];
            if k.style.margin[3].is_auto() {
                x += auto_share;
            }
            let align = k.style.align_self.unwrap_or(st.align_items);
            let total = k.h + k.m[0] + k.m[2];
            let ta = k.style.margin[0].is_auto();
            let ba = k.style.margin[2].is_auto();
            let dy = if ta && ba {
                (lh - total) / 2
            } else if ta {
                lh - total
            } else {
                match align {
                    AlignItems::Center => (lh - total) / 2,
                    AlignItems::End => lh - total,
                    AlignItems::Stretch => {
                        if k.style.height.is_auto() && !matches!(k.kind, Kind::Image(_) | Kind::Control(_)) {
                            k.h = k.h.max(lh - k.m[0] - k.m[2]);
                        }
                        0
                    }
                    AlignItems::Start => 0,
                }
            };
            k.x = offx + x + k.m[3];
            k.y = offy + y + dy.max(0) + k.m[0];
            x += k.w + k.m[1] + k.m[3] + gap_c + between;
            if k.style.margin[1].is_auto() {
                x += auto_share;
            }
        }
        y += lh;
        if li + 1 < lines.len() {
            y += gap_r;
        }
    }
    y
}

fn column(kids: &mut [LBox], order: &[usize], st: &Style, cw: i32, inner_h: Option<i32>, offx: i32, offy: i32, cx: &mut Cx) -> i32 {
    let gap_r = vsp(st.gap[0].px(None).unwrap_or(0.0)).max(0);
    let mut total = 0;
    let mut grow_sum = 0f32;
    for &i in order {
        let k = &mut kids[i];
        resolve_edges(k, cw);
        let mh = k.m[1] + k.m[3];
        let align = k.style.align_self.unwrap_or(st.align_items);
        let auto_m = k.style.margin[1].is_auto() || k.style.margin[3].is_auto();
        let fixed = matches!(k.kind, Kind::Image(_) | Kind::Control(_) | Kind::Table) || spec_w(k, cw).is_some();
        if fixed {
            layout_box(k, cw, None, None, Pos::default(), cx);
        } else if align == AlignItems::Stretch && !auto_m {
            let w = clamp_w(k, (cw - mh).max(0), cw);
            layout_box(k, cw, None, Some(w), Pos::default(), cx);
        } else {
            layout_shrink(k, cw, None, cx);
        }
        total += k.h + k.m[0] + k.m[2];
        grow_sum += k.style.grow.max(0.0);
    }
    let n = order.len() as i32;
    total += gap_r * (n - 1).max(0);
    let mut y = 0;
    let mut between = 0;
    if let Some(ih) = inner_h {
        let free = ih - total;
        if free > 0 {
            if grow_sum > 0.0 {
                let mut acc = 0f32;
                let mut prev = 0;
                for &i in order {
                    let k = &mut kids[i];
                    acc += free as f32 * k.style.grow.max(0.0) / grow_sum;
                    let share = acc.round() as i32 - prev;
                    prev += share;
                    k.h += share;
                }
                total = ih;
            } else {
                match st.justify {
                    Justify::Center => y = free / 2,
                    Justify::End => y = free,
                    Justify::Between => between = if n > 1 { free / (n - 1) } else { 0 },
                    Justify::Around => {
                        between = free / n;
                        y = between / 2;
                    }
                    Justify::Evenly => {
                        between = free / (n + 1);
                        y = between;
                    }
                    Justify::Start => {}
                }
                total = ih;
            }
        }
    }
    for &i in order {
        let k = &mut kids[i];
        let align = k.style.align_self.unwrap_or(st.align_items);
        let la = k.style.margin[3].is_auto();
        let ra = k.style.margin[1].is_auto();
        let free = (cw - k.w - k.m[1] - k.m[3]).max(0);
        let dx = if la && ra {
            free / 2
        } else if la {
            free
        } else if ra {
            0
        } else {
            match align {
                AlignItems::Center => free / 2,
                AlignItems::End => free,
                _ => 0,
            }
        };
        k.x = offx + dx + k.m[3];
        k.y = offy + y + k.m[0];
        y += k.h + k.m[0] + k.m[2] + gap_r + between;
    }
    total
}

pub fn layout_flex(b: &mut LBox, cw: i32, inner_h: Option<i32>, cx: &mut Cx) -> i32 {
    let mut kids = take(b);
    let st = b.style.clone();
    let offx = b.bd[3] + b.pd[3];
    let offy = b.bd[0] + b.pd[0];
    for k in kids.iter_mut().filter(|k| k.ph_only) {
        layout_box(k, cw, None, None, Pos::default(), cx);
        k.x = offx;
        k.y = offy;
    }
    let order = order_of(&kids, &st);
    let h = if is_column(&st) {
        column(&mut kids, &order, &st, cw, inner_h, offx, offy, cx)
    } else {
        row(&mut kids, &order, &st, cw, inner_h, offx, offy, cx)
    };
    b.content = Content::Blocks(kids);
    h
}

pub fn flex_intrinsic(b: &mut LBox, cx: &mut Cx) -> (i32, i32) {
    let mut kids = take(b);
    let st = b.style.clone();
    let gap = hx(st.gap[1].px(None).unwrap_or(0.0)).max(0);
    let col = is_column(&st);
    let (mut mn, mut mx) = (0, 0);
    let mut n = 0;
    for k in kids.iter_mut().filter(|k| !k.ph_only) {
        let (mut a, mut c) = intrinsic(k, cx);
        let mh = (k.m[1] + k.m[3]).max(0);
        if !col {
            if let Some(px) = k.style.basis.px(None) {
                if !matches!(k.style.basis, Len::Auto | Len::Content) && px > 0.0 {
                    c = hx(px) + if k.style.border_box { 0 } else { hpb(k) };
                    a = a.min(c);
                }
            }
            if k.style.overflow_x != Overflow::Visible {
                a = hpb(k);
            }
        }
        a += mh;
        c += mh;
        if col || st.flex_wrap {
            mn = mn.max(a);
        } else {
            mn += a;
        }
        if col {
            mx = mx.max(c);
        } else {
            mx += c;
        }
        n += 1;
    }
    if !col && n > 1 {
        mx += gap * (n - 1);
        if !st.flex_wrap {
            mn += gap * (n - 1);
        }
    }
    b.content = Content::Blocks(kids);
    (mn, mx)
}

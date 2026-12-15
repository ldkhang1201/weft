use crate::boxtree::*;
use crate::layout::*;
use crate::style::*;
use std::rc::Rc;

struct Pl {
    i: usize,
    c: Option<usize>,
    cs: usize,
    r: Option<usize>,
    rs: usize,
}

fn take(b: &mut LBox) -> Vec<LBox> {
    match std::mem::replace(&mut b.content, Content::None) {
        Content::Blocks(v) => v,
        _ => Vec::new(),
    }
}

type Names = Rc<Vec<Vec<String>>>;

fn tracks_for(st: &Style, cw: i32, gap: i32) -> (Vec<Track>, Names) {
    let none: Names = Rc::new(Vec::new());
    match &st.grid_cols {
        GridTemplate::List(v, names) => (v.clone(), names.clone()),
        GridTemplate::AutoRepeat(min) => {
            let mw = hx(*min).max(1);
            let n = ((cw + gap) / (mw + gap)).max(1) as usize;
            (vec![Track::fr(1.0); n], none)
        }
        GridTemplate::None | GridTemplate::Subgrid => match &st.grid_areas {
            Some(a) => (vec![Track::fr(1.0); a.first().map(|r| r.len()).unwrap_or(1).max(1)], none),
            None => (vec![Track::fr(1.0)], none),
        },
    }
}

fn named(names: &Names, name: &str, end: bool) -> Option<usize> {
    let suffixed = format!("{}-{}", name, if end { "end" } else { "start" });
    names
        .iter()
        .position(|slot| slot.iter().any(|n| n == &suffixed))
        .or_else(|| names.iter().position(|slot| slot.iter().any(|n| n == name)))
}

fn line(l: &GridLine, n: usize, names: &Names, end: bool) -> Option<usize> {
    match l {
        GridLine::Line(v) => Some(if *v > 0 { (*v - 1) as usize } else { (n as i32 + 1 + *v).max(0) as usize }),
        GridLine::Named(name) => named(names, name, end),
        _ => None,
    }
}

fn span(a: &GridLine, b: &GridLine, n: usize, names: &Names) -> (Option<usize>, usize) {
    let s = line(a, n, names, false);
    let e = line(b, n, names, true);
    let count = |g: &GridLine| match g {
        GridLine::Span(k) => Some((*k).max(1) as usize),
        _ => None,
    };
    match (s, e) {
        (Some(s), Some(e)) => (Some(s), if e > s { e - s } else { 1 }),
        (Some(s), None) => {
            if let (GridLine::Named(name), GridLine::Auto) = (a, b) {
                if let Some(e) = named(names, name, true) {
                    if e > s {
                        return (Some(s), e - s);
                    }
                }
            }
            (Some(s), count(b).unwrap_or(1))
        }
        (None, Some(e)) => {
            let k = count(a).unwrap_or(1);
            (Some(e.saturating_sub(k)), k)
        }
        (None, None) => (None, count(a).or(count(b)).unwrap_or(1)),
    }
}

fn free_at(occ: &mut Vec<Vec<bool>>, r: usize, c: usize, rs: usize, cs: usize, n: usize) -> bool {
    if c + cs > n {
        return false;
    }
    while occ.len() < r + rs {
        occ.push(vec![false; n]);
    }
    (r..r + rs).all(|rr| (c..c + cs).all(|cc| !occ[rr][cc]))
}

fn mark(occ: &mut Vec<Vec<bool>>, r: usize, c: usize, rs: usize, cs: usize, n: usize) {
    while occ.len() < r + rs {
        occ.push(vec![false; n]);
    }
    for row in occ.iter_mut().skip(r).take(rs) {
        for slot in row.iter_mut().skip(c).take(cs) {
            *slot = true;
        }
    }
}

pub fn layout_grid(b: &mut LBox, cw: i32, _inner_h: Option<i32>, cx: &mut Cx) -> i32 {
    let mut kids = take(b);
    let st = b.style.clone();
    let offx = b.bd[3] + b.pd[3];
    let offy = b.bd[0] + b.pd[0];
    let base = Some(cw as f32 * CW);
    let gap_c = hx(st.gap[1].px(base).unwrap_or(0.0)).max(0);
    let gap_r = vsp(st.gap[0].px(None).unwrap_or(0.0)).max(0);
    for k in kids.iter_mut().filter(|k| k.ph_only) {
        layout_box(k, cw, None, None, Pos::default(), cx);
        k.x = offx;
        k.y = offy;
    }
    let mut order: Vec<usize> = (0..kids.len()).filter(|&i| !kids[i].ph_only).collect();
    order.sort_by_key(|&i| kids[i].style.order);
    let (mut tracks, names) = tracks_for(&st, cw, gap_c);
    let mut pls: Vec<Pl> = Vec::new();
    for &i in &order {
        let ks = &kids[i].style;
        let mut pl = Pl { i, c: None, cs: 1, r: None, rs: 1 };
        let area = ks.grid_area.as_ref().and_then(|name| {
            let areas = st.grid_areas.as_ref()?;
            let mut r0 = usize::MAX;
            let mut r1 = 0;
            let mut c0 = usize::MAX;
            let mut c1 = 0;
            for (r, row) in areas.iter().enumerate() {
                for (c, cell) in row.iter().enumerate() {
                    if cell.as_str() == &**name {
                        r0 = r0.min(r);
                        r1 = r1.max(r);
                        c0 = c0.min(c);
                        c1 = c1.max(c);
                    }
                }
            }
            if r0 == usize::MAX {
                None
            } else {
                Some((r0, r1 - r0 + 1, c0, c1 - c0 + 1))
            }
        });
        if let Some((r, rs, c, cs)) = area {
            pl.r = Some(r);
            pl.rs = rs;
            pl.c = Some(c);
            pl.cs = cs;
        } else if let Some(name) = ks.grid_area.as_ref().filter(|n| named(&names, n, false).is_some()) {
            let g = GridLine::Named(name.clone());
            let (c, cs) = span(&g, &GridLine::Auto, tracks.len(), &names);
            pl.c = c;
            pl.cs = cs;
        } else {
            let none: Names = Rc::new(Vec::new());
            let (c, cs) = span(&ks.grid_col.0, &ks.grid_col.1, tracks.len(), &names);
            let (r, rs) = span(&ks.grid_row.0, &ks.grid_row.1, 1, &none);
            pl.c = c;
            pl.cs = cs;
            pl.r = if matches!(ks.grid_row.0, GridLine::Line(v) if v > 0) { r } else { None };
            pl.rs = rs.min(50);
        }
        let need = pl.c.unwrap_or(0) + pl.cs;
        if need > tracks.len() && need <= 64 {
            tracks.resize(need, Track::auto());
        }
        pl.cs = pl.cs.min(tracks.len()).max(1);
        if let Some(c) = pl.c {
            pl.c = Some(c.min(tracks.len() - pl.cs));
        }
        pls.push(pl);
    }
    let n = tracks.len();
    let mut occ: Vec<Vec<bool>> = Vec::new();
    for pl in pls.iter().filter(|p| p.c.is_some() && p.r.is_some()) {
        mark(&mut occ, pl.r.unwrap(), pl.c.unwrap(), pl.rs, pl.cs, n);
    }
    let (mut cur_r, mut cur_c) = (0usize, 0usize);
    for pl in pls.iter_mut() {
        if pl.c.is_some() && pl.r.is_some() {
            continue;
        }
        if let Some(c) = pl.c {
            let mut r = cur_r;
            while !free_at(&mut occ, r, c, pl.rs, pl.cs, n) && r < 5000 {
                r += 1;
            }
            pl.r = Some(r);
        } else if let Some(r) = pl.r {
            let c = (0..n).find(|&c| free_at(&mut occ, r, c, pl.rs, pl.cs, n)).unwrap_or(0);
            pl.c = Some(c);
        } else {
            let (mut r, mut c) = (cur_r, cur_c);
            loop {
                if c + pl.cs > n {
                    r += 1;
                    c = 0;
                }
                if free_at(&mut occ, r, c, pl.rs, pl.cs, n) || r > 5000 {
                    break;
                }
                c += 1;
            }
            pl.r = Some(r);
            pl.c = Some(c);
            cur_r = r;
            cur_c = c + pl.cs;
        }
        mark(&mut occ, pl.r.unwrap(), pl.c.unwrap(), pl.rs, pl.cs, n);
    }
    let mut cmin = vec![0i32; n];
    let mut cmax = vec![0i32; n];
    for pl in pls.iter().filter(|p| p.cs == 1) {
        let c = pl.c.unwrap();
        if matches!(tracks[c].min, TSize::Auto) || matches!(tracks[c].max, TSize::Auto) {
            let k = &mut kids[pl.i];
            let (mn, mx) = intrinsic(k, cx);
            let mh = (k.m[1] + k.m[3]).max(0);
            cmin[c] = cmin[c].max(mn + mh);
            cmax[c] = cmax[c].max(mx + mh);
        }
    }
    let total_gap = gap_c * (n as i32 - 1).max(0);
    let mut colw = vec![0i32; n];
    let mut limit = vec![0i32; n];
    let mut flex = vec![0f32; n];
    for i in 0..n {
        colw[i] = match &tracks[i].min {
            TSize::Len(l) => hx(l.px(base).unwrap_or(0.0)).max(0),
            TSize::Auto => cmin[i],
            TSize::Fr(_) => 0,
        };
        match &tracks[i].max {
            TSize::Len(l) => limit[i] = hx(l.px(base).unwrap_or(0.0)).max(colw[i]),
            TSize::Auto => limit[i] = cmax[i].max(colw[i]),
            TSize::Fr(f) => {
                flex[i] = f.max(0.0);
                limit[i] = colw[i];
            }
        }
    }
    let mut free = cw - total_gap - colw.iter().sum::<i32>();
    if free < 0 {
        let soft: i32 = (0..n).filter(|&i| matches!(tracks[i].min, TSize::Auto)).map(|i| colw[i]).sum();
        if soft > 0 {
            let cut = (-free).min(soft - 1).max(0);
            let mut acc = 0f32;
            let mut prev = 0;
            for i in 0..n {
                if matches!(tracks[i].min, TSize::Auto) {
                    acc += cut as f32 * colw[i] as f32 / soft as f32;
                    let share = (acc.round() as i32 - prev).min(colw[i]);
                    prev += share;
                    colw[i] -= share;
                    limit[i] = limit[i].min(colw[i]);
                }
            }
            free = cw - total_gap - colw.iter().sum::<i32>();
        }
    }
    while free > 0 {
        let growable: Vec<usize> = (0..n).filter(|&i| flex[i] == 0.0 && colw[i] < limit[i]).collect();
        if growable.is_empty() {
            break;
        }
        let share = (free / growable.len() as i32).max(1);
        for i in growable {
            let add = share.min(limit[i] - colw[i]).min(free);
            colw[i] += add;
            free -= add;
            if free <= 0 {
                break;
            }
        }
    }
    let fsum: f32 = flex.iter().sum();
    if free > 0 && fsum > 0.0 {
        let mut acc = 0f32;
        let mut prev = 0;
        for i in 0..n {
            if flex[i] > 0.0 {
                acc += free as f32 * flex[i] / fsum;
                let share = acc.round() as i32 - prev;
                prev += share;
                colw[i] += share;
            }
        }
    } else if free > 0 {
        let autos: Vec<usize> = (0..n).filter(|&i| matches!(tracks[i].max, TSize::Auto)).collect();
        for (k, &i) in autos.iter().enumerate() {
            colw[i] += free / autos.len() as i32 + if (k as i32) < free % autos.len() as i32 { 1 } else { 0 };
        }
    }
    let mut colx = vec![0i32; n + 1];
    let mut x = 0;
    for i in 0..n {
        colx[i] = x;
        x += colw[i] + gap_c;
    }
    let nrows = occ.len();
    let mut row_h = vec![0i32; nrows];
    for pl in &pls {
        let (c, r) = (pl.c.unwrap(), pl.r.unwrap());
        let w: i32 = colw[c..c + pl.cs].iter().sum::<i32>() + gap_c * (pl.cs as i32 - 1);
        let k = &mut kids[pl.i];
        resolve_edges(k, w);
        let fixed = matches!(k.kind, Kind::Image(_) | Kind::Control(_) | Kind::Table) || spec_w(k, w).is_some();
        if fixed {
            layout_box(k, w, None, None, Pos::default(), cx);
        } else {
            let fw = clamp_w(k, (w - k.m[1] - k.m[3]).max(0), w);
            layout_box(k, w, None, Some(fw), Pos::default(), cx);
        }
        k.x += offx + colx[c];
        if pl.rs == 1 && r < nrows {
            row_h[r] = row_h[r].max(k.h + k.m[0] + k.m[2]);
        }
    }
    for pl in pls.iter().filter(|p| p.rs > 1) {
        let r = pl.r.unwrap();
        let end = (r + pl.rs).min(nrows);
        let k = &kids[pl.i];
        let have: i32 = row_h[r..end].iter().sum::<i32>() + gap_r * (end - r) as i32 - gap_r;
        let need = k.h + k.m[0] + k.m[2];
        if need > have && end > r {
            row_h[end - 1] += need - have;
        }
    }
    let mut row_y = vec![0i32; nrows + 1];
    let mut y = 0;
    for r in 0..nrows {
        row_y[r] = y;
        y += row_h[r];
        if r + 1 < nrows && row_h[r] > 0 {
            y += gap_r;
        }
    }
    for pl in &pls {
        let r = pl.r.unwrap().min(nrows.saturating_sub(1));
        let end = (r + pl.rs).min(nrows).max(r + 1);
        let k = &mut kids[pl.i];
        k.y = offy + row_y[r] + k.m[0];
        let full = row_y[end - 1] + row_h[end - 1] - row_y[r];
        let align = k.style.align_self.unwrap_or(st.align_items);
        if align == AlignItems::Stretch && k.style.height.is_auto() && !matches!(k.kind, Kind::Image(_) | Kind::Control(_)) {
            k.h = k.h.max(full - k.m[0] - k.m[2]);
        } else if align == AlignItems::Center {
            k.y += ((full - k.h - k.m[0] - k.m[2]) / 2).max(0);
        } else if align == AlignItems::End {
            k.y += (full - k.h - k.m[0] - k.m[2]).max(0);
        }
    }
    b.content = Content::Blocks(kids);
    y
}

pub fn grid_intrinsic(b: &mut LBox, cx: &mut Cx) -> (i32, i32) {
    let mut kids = take(b);
    let st = b.style.clone();
    let gap = hx(st.gap[1].px(None).unwrap_or(0.0)).max(0);
    let (tracks, names) = tracks_for(&st, 0, gap);
    let n = tracks.len().max(1);
    let auto_repeat = matches!(st.grid_cols, GridTemplate::AutoRepeat(_));
    let (mut amax, mut cmax, mut csum, mut count) = (0, 0, 0, 0);
    for k in kids.iter_mut().filter(|k| !k.ph_only) {
        let (a, c) = intrinsic(k, cx);
        let mh = (k.m[1] + k.m[3]).max(0);
        let cs = if auto_repeat {
            1
        } else if k.style.grid_area.is_some() {
            n
        } else {
            span(&k.style.grid_col.0, &k.style.grid_col.1, n, &names).1.clamp(1, n)
        } as i32;
        let inner_gaps = gap * (cs - 1);
        amax = amax.max(((a + mh - inner_gaps).max(0) + cs - 1) / cs);
        cmax = cmax.max(((c + mh - inner_gaps).max(0) + cs - 1) / cs);
        csum += c + mh;
        count += 1;
    }
    b.content = Content::Blocks(kids);
    if auto_repeat {
        return (amax, csum + gap * (count - 1).max(0));
    }
    let gaps = gap * (n as i32 - 1);
    let (mut mn, mut mx) = (gaps, gaps);
    for t in &tracks {
        mn += match &t.min {
            TSize::Len(l) => hx(l.px(None).unwrap_or(0.0)).max(0),
            _ => amax,
        };
        mx += match &t.max {
            TSize::Len(l) => hx(l.px(None).unwrap_or(0.0)).max(0),
            _ => cmax,
        };
    }
    (mn, mx.max(mn))
}

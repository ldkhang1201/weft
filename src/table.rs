use crate::boxtree::*;
use crate::layout::*;
use crate::style::*;

struct Info {
    ncols: usize,
    place: Vec<Vec<(usize, usize, usize)>>,
    owner: Vec<Vec<u32>>,
    min: Vec<i32>,
    max: Vec<i32>,
    vlines: bool,
    hlines: bool,
}

fn cells(row: &LBox) -> &[LBox] {
    match &row.content {
        Content::Blocks(v) => v,
        _ => &[],
    }
}

fn cells_mut(row: &mut LBox) -> &mut [LBox] {
    match &mut row.content {
        Content::Blocks(v) => v,
        _ => &mut [],
    }
}

fn split(b: &mut LBox) -> (Vec<LBox>, Vec<LBox>) {
    match std::mem::replace(&mut b.content, Content::None) {
        Content::Blocks(v) => v.into_iter().partition(|k| k.caption),
        _ => (Vec::new(), Vec::new()),
    }
}

fn join(b: &mut LBox, mut caps: Vec<LBox>, rows: Vec<LBox>) {
    caps.extend(rows);
    b.content = Content::Blocks(caps);
}

fn measure(rows: &mut [LBox], cx: &mut Cx, compact: bool) -> Info {
    let nrows = rows.len();
    let mut owner: Vec<Vec<u32>> = vec![Vec::new(); nrows];
    let mut place = Vec::with_capacity(nrows);
    let mut ncols = 0;
    let mut id = 0u32;
    let mut vlines = false;
    let mut hlines = false;
    for r in 0..nrows {
        let mut c = 0;
        let mut pl = Vec::new();
        for cell in cells(&rows[r]) {
            while c < owner[r].len() && owner[r][c] != 0 {
                c += 1;
            }
            id += 1;
            let cs = cell.colspan.clamp(1, 500);
            let rs = cell.rowspan.clamp(1, nrows - r);
            for row in owner.iter_mut().skip(r).take(rs) {
                if row.len() < c + cs {
                    row.resize(c + cs, 0);
                }
                for slot in row.iter_mut().skip(c).take(cs) {
                    *slot = id;
                }
            }
            pl.push((c, cs, rs));
            c += cs;
            let s = &cell.style;
            vlines |= s.border[1].visible() || s.border[3].visible();
            hlines |= s.border[0].visible() || s.border[2].visible();
        }
        ncols = ncols.max(owner[r].len());
        place.push(pl);
    }
    for row in owner.iter_mut() {
        row.resize(ncols, 0);
    }
    let ruled = vlines || hlines;
    let mut min = vec![0; ncols];
    let mut max = vec![0; ncols];
    for pass in 0..2 {
        for r in 0..nrows {
            for (k, cell) in cells_mut(&mut rows[r]).iter_mut().enumerate() {
                let (c, cs, _) = place[r][k];
                cell.no_border = ruled;
                if cell.squeeze != compact {
                    cell.squeeze = compact;
                    cell.iw = None;
                }
                let (mn, mx) = intrinsic(cell, cx);
                if pass == 0 && cs == 1 {
                    min[c] = min[c].max(mn);
                    max[c] = max[c].max(mx);
                } else if pass == 1 && cs > 1 {
                    let seps = cs as i32 - 1;
                    for (arr, want) in [(&mut min, mn), (&mut max, mx)] {
                        let cur: i32 = arr[c..c + cs].iter().sum::<i32>() + seps;
                        if want > cur {
                            let d = want - cur;
                            for i in 0..cs {
                                arr[c + i] += d / cs as i32 + if (i as i32) < d % cs as i32 { 1 } else { 0 };
                            }
                        }
                    }
                }
            }
        }
    }
    for i in 0..ncols {
        max[i] = max[i].max(min[i]);
    }
    Info { ncols, place, owner, min, max, vlines, hlines }
}

fn chrome(b: &LBox, info: &Info) -> i32 {
    let sep = if info.ncols > 1 { info.ncols as i32 - 1 } else { 0 };
    sep + if info.vlines { 2 } else { 0 } + hpb(b)
}

pub fn table_intrinsic(b: &mut LBox, cx: &mut Cx) -> (i32, i32) {
    let (caps, mut rows) = split(b);
    let info = measure(&mut rows, cx, false);
    b.no_border = info.vlines || info.hlines;
    resolve_edges(b, 0);
    let ch = chrome(b, &info);
    let mut mn = info.min.iter().sum::<i32>() + ch;
    let mut mx = info.max.iter().sum::<i32>() + ch;
    let mut caps = caps;
    for cap in caps.iter_mut() {
        let c = intrinsic(cap, cx).0;
        mn = mn.max(c);
        mx = mx.max(c);
    }
    if let Some(px) = b.style.width.px(None) {
        let w = hx(px).max(mn);
        mn = w;
        mx = w;
    }
    join(b, caps, rows);
    (mn, mx)
}

fn shift(b: &mut LBox, dy: i32) {
    for f in b.frags.iter_mut() {
        f.y += dy;
    }
    for p in b.phs.iter_mut() {
        p.2 += dy;
    }
    match &mut b.content {
        Content::Blocks(v) => {
            for k in v.iter_mut() {
                k.y += dy;
            }
        }
        Content::Inline(items) => {
            for it in items.iter_mut() {
                if let Item::Atom(a) = it {
                    a.y += dy;
                }
            }
        }
        Content::None => {}
    }
}

pub fn layout_table(b: &mut LBox, cb_w: i32, forced_w: Option<i32>, cx: &mut Cx) {
    let (mut caps, mut rows) = split(b);
    let mut info = measure(&mut rows, cx, false);
    let ruled = info.vlines || info.hlines;
    b.no_border = ruled;
    resolve_edges(b, cb_w);
    let n = info.ncols;
    let ch = chrome(b, &info);
    let avail = (cb_w - b.m[1] - b.m[3]).max(0);
    // Remove cell padding before wrapping data or losing columns to clipping.
    if info.min.iter().sum::<i32>() + ch > avail {
        info = measure(&mut rows, cx, true);
    }
    let smin: i32 = info.min.iter().sum();
    let smax: i32 = info.max.iter().sum();
    let specified = forced_w.or_else(|| spec_w(b, cb_w).map(|w| clamp_w(b, w, cb_w)));
    let mut cap_min = 0;
    for cap in caps.iter_mut() {
        cap_min = cap_min.max(intrinsic(cap, cx).0);
    }
    let natural = (smax + ch).min(avail.max(smin + ch));
    let specified = match specified {
        None if cap_min > natural => Some(cap_min.min(avail.max(natural))),
        other => other,
    };
    let target = match specified {
        Some(w) => w.max(smin + ch),
        None => clamp_w(b, (smax + ch).min(avail.max(smin + ch)), cb_w).max(smin + ch),
    };
    let budget = (target - ch).max(0);
    let mut cols = vec![0; n];
    // Keep short values intact and let the widest columns wrap first.
    let mut cap = 16;
    while cap > 1 && info.min.iter().map(|m| (*m).min(cap)).sum::<i32>() + ch > avail {
        cap -= 1;
    }
    let soft: Vec<i32> = info.min.iter().map(|m| (*m).min(cap)).collect();
    let ssoft: i32 = soft.iter().sum();
    let want = specified.unwrap_or(avail).min(avail.max(ssoft + ch));
    if n > 0 && smin + ch > want && ssoft < smin {
        let room = (want - ch - ssoft).max(0);
        let span = smin - ssoft;
        let mut used = 0;
        for i in 0..n {
            cols[i] = soft[i] + (info.min[i] - soft[i]) * room.min(span) / span;
            used += cols[i];
        }
        let mut left = (want - ch - used).max(0);
        let mut i = 0;
        let mut guard = 0;
        while left > 0 && guard < n * 4 {
            if cols[i % n] < info.min[i % n] {
                cols[i % n] += 1;
                left -= 1;
            }
            i += 1;
            guard += 1;
        }
    } else if n > 0 {
        if budget >= smax {
            let extra = if specified.is_some() { budget - smax } else { 0 };
            let mut given = 0;
            for i in 0..n {
                let share = if smax > 0 { extra * info.max[i] / smax } else { extra / n as i32 };
                cols[i] = info.max[i] + share;
                given += share;
            }
            let mut left = extra - given;
            let mut i = 0;
            while left > 0 {
                cols[i % n] += 1;
                left -= 1;
                i += 1;
            }
        } else if budget > smin {
            let span = (smax - smin).max(1);
            let room = budget - smin;
            let mut used = 0;
            for i in 0..n {
                cols[i] = info.min[i] + (info.max[i] - info.min[i]) * room / span;
                used += cols[i];
            }
            let mut left = budget - used;
            let mut i = 0;
            let mut guard = 0;
            while left > 0 && guard < n * 4 {
                if cols[i % n] < info.max[i % n] {
                    cols[i % n] += 1;
                    left -= 1;
                }
                i += 1;
                guard += 1;
            }
        } else {
            cols = info.min.clone();
        }
    }
    let inner_w = cols.iter().sum::<i32>() + if n > 1 { n as i32 - 1 } else { 0 };
    let w = if n == 0 { target } else { inner_w + if info.vlines { 2 } else { 0 } + hpb(b) };
    let left = b.bd[3] + b.pd[3] + if info.vlines { 1 } else { 0 };
    let mut colx = vec![0; n + 1];
    let mut x = 0;
    for i in 0..n {
        colx[i] = x;
        x += cols[i] + 1;
    }
    let mut y = b.bd[0] + b.pd[0];
    for cap in caps.iter_mut().filter(|c| !c.style.caption_bottom) {
        layout_box(cap, w, None, Some(w), Pos::default(), cx);
        cap.x = 0;
        cap.y = y;
        y += cap.h;
    }
    let top_rule = y;
    if ruled {
        y += 1;
    }
    let nrows = rows.len();
    let mut row_h = vec![0; nrows];
    for r in 0..nrows {
        for (k, cell) in cells_mut(&mut rows[r]).iter_mut().enumerate() {
            let (c, cs, rs) = info.place[r][k];
            let cwid: i32 = cols[c..c + cs].iter().sum::<i32>() + cs as i32 - 1;
            cell.no_border = ruled;
            layout_box(cell, cwid, None, Some(cwid), Pos::default(), cx);
            if rs == 1 {
                row_h[r] = row_h[r].max(cell.h);
            }
        }
    }
    for r in 0..nrows {
        for (k, cell) in cells(&rows[r]).iter().enumerate() {
            let (_, _, rs) = info.place[r][k];
            if rs > 1 {
                let have: i32 = row_h[r..r + rs].iter().sum();
                if cell.h > have {
                    row_h[r + rs - 1] += cell.h - have;
                }
            }
        }
    }
    let mut row_y = vec![0; nrows + 1];
    let mut hseps = Vec::new();
    for r in 0..nrows {
        row_y[r] = y;
        y += row_h[r];
        let header = matches!(rows[r].kind, Kind::Row { header: true });
        let next_header = r + 1 < nrows && matches!(rows[r + 1].kind, Kind::Row { header: true });
        if ruled && header && !next_header && r + 1 < nrows {
            hseps.push(y);
            y += 1;
        }
    }
    row_y[nrows] = y;
    let bottom_rule = y;
    if ruled {
        y += 1;
    }
    for r in 0..nrows {
        let row = &mut rows[r];
        row.x = left;
        row.y = row_y[r];
        row.w = inner_w;
        row.h = row_h[r];
        row.m = [0; 4];
        row.bd = [0; 4];
        row.pd = [0; 4];
        for (k, cell) in cells_mut(row).iter_mut().enumerate() {
            let (c, _, rs) = info.place[r][k];
            let full = row_y[(r + rs).min(nrows) - 1] + row_h[(r + rs).min(nrows) - 1] - row_y[r];
            let dy = match cell.style.valign {
                VAlign::Middle => (full - cell.h) / 2,
                VAlign::Bottom => full - cell.h,
                _ => 0,
            };
            if dy > 0 {
                shift(cell, dy);
            }
            cell.x = colx[c];
            cell.y = 0;
            cell.h = full.max(cell.h);
        }
    }
    if ruled {
        let x0 = b.bd[3] + b.pd[3];
        let x1 = x0 + inner_w + if info.vlines { 1 } else { -1 };
        let mut rule_rows = vec![top_rule, bottom_rule];
        rule_rows.extend(hseps.iter().copied());
        for &ry in &rule_rows {
            b.rules.push((true, x0, x1, ry));
        }
        if info.vlines {
            b.rules.push((false, x0, top_rule, bottom_rule));
            b.rules.push((false, x1, top_rule, bottom_rule));
            for r in 0..nrows {
                if row_h[r] == 0 {
                    continue;
                }
                for c in 1..n {
                    if info.owner[r][c] == info.owner[r][c - 1] && info.owner[r][c] != 0 {
                        continue;
                    }
                    let lx = left + colx[c] - 1;
                    let y0 = if rule_rows.contains(&(row_y[r] - 1)) { row_y[r] - 1 } else { row_y[r] };
                    let end = row_y[r] + row_h[r];
                    let y1 = if rule_rows.contains(&end) { end } else { end - 1 };
                    b.rules.push((false, lx, y0, y1));
                }
            }
        }
    }
    for cap in caps.iter_mut().filter(|c| c.style.caption_bottom) {
        layout_box(cap, w, None, Some(w), Pos::default(), cx);
        cap.x = 0;
        cap.y = y;
        y += cap.h;
    }
    let h = y + b.bd[2] + b.pd[2];
    let mut center = 0;
    if !b.inline_level && !b.item && forced_w.is_none() {
        let free = cb_w - w - b.m[1] - b.m[3];
        if free > 0 {
            let la = b.style.margin[3].is_auto();
            let ra = b.style.margin[1].is_auto();
            if la && ra {
                center = free / 2;
            } else if la {
                center = free;
            }
        }
    }
    b.x = b.m[3] + center;
    b.w = w;
    b.h = h;
    join(b, caps, rows);
}

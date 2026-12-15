use super::{App, Loading, Mode, Msg, Prompt};
use crate::{paint, pdf, pix};
use crossterm::event::KeyCode;

pub(super) const PIXEL_KEYS: &str =
    " [ ] pages  p jump  +/- zoom  0 fit  c colors  i text  / find  H back  ? help  q quit";
pub(super) const TEXT_KEYS: &str =
    " [ ] pages  p jump  / find  n/N match  i pixels  H back  ? help  q quit";

pub(super) const HELP: &[&str] = &[
    "PDF reader",
    "",
    "[ / ]           previous / next page",
    "p               jump to a page by number",
    "j / k, wheel    scroll down / up",
    "Space / b       scroll one screen down / up",
    "g / G           first / last page",
    "+ / - / 0       zoom in / out / fit width",
    "h / l           pan left / right",
    "c               terminal / original colors",
    "i               switch between text and pixels",
    "/               search in text view",
    "n / N           next / previous match",
    "H / L           back / forward",
    "o / s           open a file or URL / search web",
    "q               quit",
    "",
    "press any key to close",
];

struct Sheet {
    raster: pdf::Raster,
    id: u32,
    cols: i32,
    rows: i32,
}

#[derive(Default)]
pub(super) struct Strip {
    sheets: std::collections::BTreeMap<usize, Sheet>,
    pending: i32,
    failed: std::collections::BTreeSet<usize>,
}

impl Strip {
    pub(super) fn page_rows(&self, number: usize) -> Option<i32> {
        self.sheets.get(&number).map(|s| s.rows)
    }

    pub(super) fn clear(&mut self, out: &mut Vec<u8>, tmux: bool) {
        for sheet in self.sheets.values() {
            pix::delete(out, sheet.id, tmux);
        }
        *self = Self::default();
    }

    // The scroll position is a page number plus a row within that page.
    // Prepending a page or dropping an old one never moves the visible text.
    fn position(&mut self, anchor: usize, offset: i32, count: usize, height: i32) -> (usize, i32) {
        let mut first = anchor;
        let mut before = 0;
        while let Some(sheet) = self.sheets.get(&(first - 1)) {
            before += sheet.rows;
            first -= 1;
        }
        let mut last = anchor;
        let mut total = before + self.sheets[&anchor].rows;
        while let Some(sheet) = self.sheets.get(&(last + 1)) {
            total += sheet.rows;
            last += 1;
        }
        // Stop at the loaded edge until the next page is ready. Carry the
        // remaining motion across the seam without showing a blank viewport.
        let wanted = before + offset + self.pending;
        let max = (total - height).max(if last == count { 0 } else { before });
        let mut y = wanted.clamp(0, max);
        self.pending = if (wanted < 0 && first > 1) || (wanted > max && last < count) {
            (wanted - y).clamp(-height, height)
        } else {
            0
        };
        while first < last && y >= self.sheets[&first].rows {
            y -= self.sheets[&first].rows;
            first += 1;
        }
        (first, y)
    }
}

impl App {
    pub(super) fn pdf(&self) -> Option<&pdf::Pdf> {
        self.page()?.pdf.as_ref()
    }

    fn pdf_mut(&mut self) -> &mut pdf::Pdf {
        self.hist[self.cur].page.pdf.as_mut().unwrap()
    }

    pub(super) fn pdf_pixels(&self) -> bool {
        self.pdf().is_some_and(|pdf| pdf.pixels)
    }

    pub(super) fn pdf_progress(&self) -> Option<String> {
        let pdf = self.pdf()?;
        let view = if pdf.pixels {
            format!("{}%", pdf.zoom)
        } else {
            "text".into()
        };
        Some(format!(" PDF {}/{}  {} ", pdf.number, pdf.pages, view))
    }

    fn request_pdf(&mut self, number: usize) {
        if self.loading.is_some() {
            return;
        }
        let pdf = self.pdf().unwrap();
        let file = pdf.input();
        let mut theme = self.theme;
        if theme.dark != self.opts.dark {
            std::mem::swap(&mut theme.fg, &mut theme.bg);
        }
        let palette = (!pdf.original_colors).then_some(theme);
        let epoch = self.epoch;
        let tx = self.tx.clone();
        self.loading = Some(Loading::Pdf);
        std::thread::spawn(move || {
            let result = file.and_then(|file| pdf::rasterize(file, number, palette));
            let _ = tx.send(Msg::Pdf(epoch, number, result));
        });
    }

    pub(super) fn render_pdf(&mut self) {
        self.matches.clear();
        let pdf = self.pdf().unwrap();
        let (anchor, count, zoom) = (pdf.number, pdf.pages, pdf.zoom);
        if !self.strip.sheets.contains_key(&anchor) {
            self.out = None;
            self.request_pdf(anchor);
            return;
        }

        let limit = pix::MAX_CELLS;
        let width = (self.w * zoom / 100).clamp(1, limit);
        for sheet in self.strip.sheets.values_mut() {
            let ratio = sheet.raster.aspect * self.cell_w as f32 / self.cell_h.max(1) as f32;
            let cols = width.min(((limit as f32 / ratio) as i32).max(1));
            let rows = ((cols as f32 * ratio).round() as i32).clamp(1, limit);
            if (sheet.cols, sheet.rows) != (cols, rows) {
                if sheet.id != 0 {
                    pix::delete(&mut self.outbox, sheet.id, self.tmux);
                }
                sheet.id = 0;
                sheet.cols = cols;
                sheet.rows = rows;
            }
        }

        let vh = self.view_h();
        self.restore_pixels(width.max(self.w), self.strip.sheets[&anchor].rows);
        let (top, y) = self.strip.position(anchor, self.sy, count, vh);
        self.pdf_mut().number = top;
        self.sy = y;
        let mut last = top;
        let mut bottom = self.strip.sheets[&top].rows - y;
        while bottom < vh {
            let Some(sheet) = self.strip.sheets.get(&(last + 1)) else {
                break;
            };
            bottom += sheet.rows;
            last += 1;
        }

        // Keep the visible pages and one neighbor on each side, even at
        // small zoom levels where several pages fit on screen at once.
        let keep = top.saturating_sub(1)..=(last + 1);
        self.strip.sheets.retain(|n, sheet| {
            if keep.contains(n) {
                return true;
            }
            if sheet.id != 0 {
                pix::delete(&mut self.outbox, sheet.id, self.tmux);
            }
            false
        });
        // Only upload new or resized placements, after dropping offscreen pages.
        for sheet in self.strip.sheets.values_mut().filter(|s| s.id == 0) {
            sheet.id = self.pix.borrow_mut().next_id();
            pix::transmit_png(
                &mut self.outbox,
                &sheet.raster.png,
                sheet.id,
                sheet.cols,
                sheet.rows,
                self.tmux,
            );
        }
        let sheets = self
            .strip
            .sheets
            .range(top..)
            .map(|(_, s)| (s.id, s.cols, s.rows));
        let out = paint::image_pages(width.max(self.w), sheets);
        self.sx = self.sx.clamp(0, (out.canvas.w - self.w).max(0));
        self.out = Some(out);

        let next = last + 1;
        let prev = top - 1;
        let order = if self.strip.pending < 0 {
            [prev, next]
        } else {
            [next, prev]
        };
        for n in order {
            if n > 0
                && n <= count
                && !self.strip.sheets.contains_key(&n)
                && !self.strip.failed.contains(&n)
            {
                self.request_pdf(n);
                break;
            }
        }
    }

    pub(super) fn scroll_pdf(&mut self, delta: i32) {
        if self.strip.pending.signum() != delta.signum() {
            self.strip.pending = 0;
        }
        let y = self.sy + delta;
        // Within a page, ordinary scrolling only shifts the viewport.
        let n = self.pdf().unwrap().number;
        if y >= 0
            && y <= self.max_scroll()
            && self
                .strip
                .sheets
                .get(&n)
                .is_some_and(|s| y < s.rows && y + self.view_h() <= s.rows)
        {
            self.sy = y;
            return;
        }
        self.strip.pending += delta;
        self.render_pdf();
    }

    pub(super) fn pdf_result(
        &mut self,
        epoch: u64,
        number: usize,
        result: Result<pdf::Raster, String>,
    ) {
        if self.epoch != epoch || !matches!(self.loading, Some(Loading::Pdf)) {
            return;
        }
        self.loading = None;
        if !self.pdf_pixels() {
            return;
        }
        let anchor = self.pdf().unwrap().number;
        if number != anchor && !self.strip.sheets.contains_key(&anchor) {
            self.render_pdf();
            return;
        }
        match result {
            Ok(raster) => {
                self.strip.failed.remove(&number);
                self.strip.sheets.insert(
                    number,
                    Sheet {
                        raster,
                        id: 0,
                        cols: 0,
                        rows: 0,
                    },
                );
            }
            Err(error) if number == anchor => {
                self.status = error;
                self.set_pdf_view(false);
                return;
            }
            Err(error) => {
                self.strip.failed.insert(number);
                self.status = format!("Page {number}: {error}");
            }
        }
        self.render_pdf();
    }

    fn set_pdf_view(&mut self, pixels: bool) {
        if pixels && !self.pix_ok {
            self.status =
                "Pixel view needs a compatible terminal. Use --images on to override detection."
                    .into();
            return;
        }
        let pdf = self.pdf_mut();
        pdf.pixels = pixels;
        self.pending_anchor = (!pixels).then(|| format!("page={}", pdf.number));
        self.sx = 0;
        self.sy = 0;
        self.reset_pix();
        self.rerender();
    }

    // Text view spans the whole document. Keep the page selection in sync
    // with scrolling and find so switching back opens the same page.
    pub(super) fn pdf_at_line(&mut self, y: i32) {
        if self.pdf().is_none_or(|pdf| pdf.pixels) {
            return;
        }
        if let Some(out) = &self.out {
            let number = out
                .anchors
                .iter()
                .filter(|(_, line)| **line <= y)
                .filter_map(|(id, _)| pdf::page_number(id))
                .max()
                .unwrap_or(1);
            self.pdf_mut().number = number;
        }
    }

    pub(super) fn pdf_jump(&mut self, number: usize, bottom: bool) {
        let Some(pdf) = self.pdf() else { return };
        if number == 0 || number > pdf.pages {
            self.status = format!("Enter a page from 1 to {}", pdf.pages);
            return;
        }
        if !pdf.pixels {
            self.goto_anchor(&format!("page={number}"));
            self.pdf_mut().number = number;
            return;
        }
        self.pdf_mut().number = number;
        self.strip.pending = 0;
        self.sy = if bottom { i32::MAX / 2 } else { 0 };
        self.sx = 0;
        self.render_pdf();
    }

    pub(super) fn pdf_key(&mut self, key: KeyCode) -> bool {
        let Some(pdf) = self.pdf() else { return false };
        match key {
            KeyCode::Char('[') => self.pdf_jump(pdf.number.saturating_sub(1).max(1), false),
            KeyCode::Char(']') => self.pdf_jump((pdf.number + 1).min(pdf.pages), false),
            KeyCode::Char('p') => self.mode = Mode::Prompt(Prompt::PdfPage, String::new()),
            KeyCode::Char('c') if pdf.pixels => {
                let original = !pdf.original_colors;
                self.pdf_mut().original_colors = original;
                if matches!(self.loading, Some(Loading::Pdf)) {
                    self.epoch += 1;
                    self.loading = None;
                }
                self.reset_pix();
                self.status = if original {
                    "Original PDF colors"
                } else {
                    "Terminal colors"
                }
                .into();
                self.render_pdf();
            }
            KeyCode::Char('i') => {
                let pixels = !pdf.pixels;
                self.status.clear();
                self.set_pdf_view(pixels);
            }
            KeyCode::Char('g') | KeyCode::Home if pdf.pixels => self.pdf_jump(1, false),
            KeyCode::Char('G') | KeyCode::End => {
                if pdf.pixels {
                    self.pdf_jump(pdf.pages, true);
                } else {
                    let pages = pdf.pages;
                    self.scroll_to(self.max_scroll());
                    self.pdf_mut().number = pages;
                }
            }
            KeyCode::Char('+' | '=' | '-' | '0') if pdf.pixels => {
                let old = pdf.zoom;
                let zoom = match key {
                    KeyCode::Char('0') => 100,
                    KeyCode::Char('-') => (old - 25).max(25),
                    _ => (old + 25).min(300),
                };
                if zoom != old {
                    self.pdf_mut().zoom = zoom;
                    self.strip.pending = 0;
                    if self.out.is_some() {
                        let centered =
                            |pos: i32, size: i32| (pos + size / 2) * zoom / old - size / 2;
                        self.sx = centered(self.sx, self.w);
                        self.sy = centered(self.sy, self.view_h());
                        // Coalesce consecutive zoom keys into one terminal upload.
                        self.relayout_at = Some(std::time::Instant::now());
                    }
                }
            }
            _ => return false,
        }
        true
    }

    pub(super) fn pdf_find(&mut self, text: &str) {
        if !text.is_empty() && self.pdf_pixels() {
            self.set_pdf_view(false);
        }
        self.find(text);
    }
}

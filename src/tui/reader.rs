use super::{App, Loading, Mode, Msg, Prompt};
use crate::{paint, pdf, pix};
use crossterm::event::KeyCode;
use std::collections::{BTreeMap, BTreeSet};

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
    // A placement becomes visible only once the entire PNG has arrived.
    id: u32,
}

struct Upload {
    number: usize,
    id: u32,
    sent: usize,
}

#[derive(Default)]
pub(super) struct Strip {
    sheets: BTreeMap<usize, Sheet>,
    pub(super) in_flight: BTreeSet<usize>,
    failed: BTreeSet<usize>,
    upload: Option<Upload>,
    order: Vec<usize>,
    backwards: bool,
    align_end: bool,
    // Keep dimensions after evicting large rasters. For unread pages,
    // use the first page we measured until their own size is available.
    aspects: BTreeMap<usize, f32>,
    fallback: Option<f32>,
    width: i32,
    cell_ratio: f32,
    visible: Vec<(usize, u32, i32, i32)>,
}

impl Strip {
    fn size(&self, number: usize) -> (i32, i32) {
        let aspect = self
            .aspects
            .get(&number)
            .copied()
            .or(self.fallback)
            .unwrap_or(1.0);
        let ratio = aspect * self.cell_ratio;
        let limit = pix::MAX_CELLS;
        let cols = self.width.min(((limit as f32 / ratio) as i32).max(1));
        let rows = ((cols as f32 * ratio).round() as i32).clamp(1, limit);
        (cols, rows)
    }

    pub(super) fn page_rows(&self, number: usize) -> Option<i32> {
        self.fallback.map(|_| self.size(number).1)
    }

    fn cancel_upload(&mut self, out: &mut Vec<u8>, tmux: bool) {
        if let Some(upload) = self.upload.take() {
            pix::delete(out, upload.id, tmux);
        }
    }

    fn reset_placements(&mut self, out: &mut Vec<u8>, tmux: bool) {
        self.cancel_upload(out, tmux);
        for sheet in self.sheets.values_mut() {
            if sheet.id != 0 {
                pix::delete(out, std::mem::take(&mut sheet.id), tmux);
            }
        }
    }

    pub(super) fn clear(&mut self, out: &mut Vec<u8>, tmux: bool) {
        self.reset_placements(out, tmux);
        *self = Self::default();
    }

    fn backtrack(&self, mut top: usize, mut y: i32) -> (usize, i32) {
        while top > 1 && y < 0 {
            top -= 1;
            y += self.size(top).1;
        }
        (top, y.max(0))
    }

    // Move by document rows, independent of raster or upload progress.
    // Only the beginning and end of the document constrain the viewport.
    fn position(
        &self,
        mut top: usize,
        mut y: i32,
        count: usize,
        height: i32,
    ) -> (usize, i32, usize) {
        // Keep End anchored as the final pages report their actual heights.
        if self.align_end {
            top = count;
            y = self.size(count).1;
        }
        (top, y) = self.backtrack(top, y);
        while top < count && y >= self.size(top).1 {
            y -= self.size(top).1;
            top += 1;
        }
        let mut last = top;
        let mut available = self.size(top).1 - y;
        while last < count && available < height {
            last += 1;
            available += self.size(last).1;
        }
        if available < height {
            // Shift back just far enough to fill the screen.
            y -= height - available;
            (top, y) = self.backtrack(top, y);
        }
        (top, y, last)
    }

    fn plan(&mut self, top: usize, last: usize, count: usize) {
        self.order.clear();
        self.order.extend(top..=last);
        // Prefetch in both directions, starting with the direction of travel.
        for distance in 1..=3 {
            let mut pair = [last + distance, top.saturating_sub(distance)];
            if self.backwards {
                pair.reverse();
            }
            self.order
                .extend(pair.into_iter().filter(|n| (1..=count).contains(n)));
        }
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
        if !matches!(self.loading, None | Some(Loading::Pdf))
            || self.strip.in_flight.len() >= 2
            || !self.strip.in_flight.insert(number)
        {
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
        let width = (self.w * zoom / 100).clamp(1, pix::MAX_CELLS);
        let cell_ratio = self.cell_w as f32 / self.cell_h.max(1) as f32;
        if self.strip.width != width || self.strip.cell_ratio != cell_ratio {
            self.strip.reset_placements(&mut self.outbox, self.tmux);
            self.strip.width = width;
            self.strip.cell_ratio = cell_ratio;
        }

        // Wait for one real page size on open, including when resuming.
        if self.strip.fallback.is_none() {
            self.out = None;
            self.request_pdf(anchor);
            return;
        }
        if let Some(rows) = self.strip.page_rows(anchor) {
            self.restore_pixels(width.max(self.w), rows);
        }
        let (top, y, last) = self.strip.position(anchor, self.sy, count, self.view_h());
        self.pdf_mut().number = top;
        self.sy = y;
        if self.strip.failed.contains(&top) {
            self.status = format!("Cannot render page {top}. Switching to text.");
            self.set_pdf_view(false);
            return;
        }
        self.strip.plan(top, last, count);

        // A graphics delete interrupts a chunked transfer. Defer eviction
        // until it finishes, or cancel it if we scrolled past that page.
        let strip = &mut self.strip;
        if strip
            .upload
            .as_ref()
            .is_some_and(|u| !strip.order.contains(&u.number))
        {
            strip.cancel_upload(&mut self.outbox, self.tmux);
        }
        if strip.upload.is_none() {
            strip.sheets.retain(|n, sheet| {
                if strip.order.contains(n) {
                    return true;
                }
                if sheet.id != 0 {
                    pix::delete(&mut self.outbox, sheet.id, self.tmux);
                }
                false
            });
        }
        let pages: Vec<_> = (top..=last)
            .map(|n| {
                let (cols, rows) = strip.size(n);
                let id = strip.sheets.get(&n).map_or(0, |s| s.id);
                (n, id, cols, rows)
            })
            .collect();
        let canvas_width = width.max(self.w);
        if pages != strip.visible
            || self
                .out
                .as_ref()
                .is_none_or(|out| out.canvas.w != canvas_width)
        {
            self.out = Some(paint::image_pages(canvas_width, pages.iter().copied()));
            strip.visible = pages;
        }
        self.sx = self.sx.clamp(0, canvas_width - self.w);

        for i in 0..self.strip.order.len() {
            let n = self.strip.order[i];
            if !self.strip.sheets.contains_key(&n) && !self.strip.failed.contains(&n) {
                self.request_pdf(n);
            }
        }
    }

    // Send a bounded batch per event-loop turn so keyboard and wheel
    // events can redraw the viewport during large background transfers.
    pub(super) fn pdf_upload_step(&mut self) -> (bool, bool) {
        let strip = &mut self.strip;
        let mut upload = if let Some(upload) = strip.upload.take() {
            upload
        } else {
            let Some(&number) = strip
                .order
                .iter()
                .find(|n| strip.sheets.get(n).is_some_and(|s| s.id == 0))
            else {
                return (false, false);
            };
            Upload {
                number,
                id: self.pix.borrow_mut().next_id(),
                sent: 0,
            }
        };
        let (cols, rows) = strip.size(upload.number);
        let sheet = strip.sheets.get_mut(&upload.number).unwrap();
        if !pix::transmit_png_part(
            &mut self.outbox,
            &sheet.raster.png,
            upload.id,
            cols,
            rows,
            self.tmux,
            &mut upload.sent,
        ) {
            strip.upload = Some(upload);
            return (true, false);
        }
        sheet.id = upload.id;
        let visible = strip.visible.iter().any(|p| p.0 == upload.number);
        self.render_pdf();
        (true, visible)
    }

    pub(super) fn scroll_pdf(&mut self, delta: i32) {
        self.strip.align_end = false;
        self.strip.backwards = delta < 0;
        self.sy = self.sy.saturating_add(delta);
        self.render_pdf();
    }

    pub(super) fn pdf_result(
        &mut self,
        epoch: u64,
        number: usize,
        result: Result<pdf::Raster, String>,
    ) {
        if self.epoch != epoch || !self.strip.in_flight.remove(&number) {
            return;
        }
        if self.strip.in_flight.is_empty() {
            self.loading = None;
        }
        if !self.pdf_pixels() {
            return;
        }
        let anchor = self.pdf().unwrap().number;
        if number != anchor && !self.strip.order.contains(&number) {
            self.render_pdf();
            return;
        }
        match result {
            Ok(raster) => {
                self.strip.fallback.get_or_insert(raster.aspect);
                self.strip.aspects.insert(number, raster.aspect);
                self.strip.sheets.insert(number, Sheet { raster, id: 0 });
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
        self.strip.backwards = number < pdf.number;
        self.restoring = None;
        self.pdf_mut().number = number;
        self.strip.align_end = bottom;
        self.sy = 0;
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
                    self.strip.align_end = false;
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

#[cfg(test)]
mod tests {
    use super::Strip;

    #[test]
    fn scroll_crosses_unrendered_pages_in_both_directions() {
        let strip = Strip {
            width: 100,
            cell_ratio: 0.5,
            fallback: Some(1.3),
            ..Strip::default()
        };
        // Three screen-down inputs on a 32-row viewport. No rasters are ready.
        assert_eq!(strip.position(1, 93, 17, 32), (2, 28, 2));
        assert_eq!(strip.position(2, 28 - 31, 17, 32), (1, 62, 2));
        assert_eq!(strip.position(17, 93, 17, 32), (17, 33, 17));
    }

    #[test]
    fn zoomed_out_view_fills_both_document_ends() {
        let mut strip = Strip {
            width: 25,
            cell_ratio: 0.5,
            fallback: Some(1.3),
            ..Strip::default()
        };
        assert_eq!(strip.position(1, -16, 5, 32), (1, 0, 2));
        strip.align_end = true;
        assert_eq!(strip.position(5, 0, 5, 32), (4, 0, 5));
        strip.aspects.insert(5, 0.8);
        assert_eq!(strip.position(4, 0, 5, 32), (3, 10, 5));
    }
}

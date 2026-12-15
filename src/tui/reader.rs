use super::{App, Loading, Mode, Msg, Prompt};
use crate::{paint, pdf, pix};
use crossterm::event::KeyCode;

pub(super) const PIXEL_KEYS: &str =
    " [ ] pages  p jump  +/- zoom  0 fit  i text  / find  H back  ? help  q quit";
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
    "i               switch between text and pixels",
    "/               search in text view",
    "n / N           next / previous match",
    "H / L           back / forward",
    "o / s           open a file or URL / search web",
    "q               quit",
    "",
    "press any key to close",
];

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

    // At most one conversion at a time. If the reader skips several pages,
    // finish the active job, discard its result and request the latest page.
    pub(super) fn render_pdf(&mut self) {
        self.reset_pix();
        self.matches.clear();
        let Some(raster) = &self.pdf_raster else {
            self.out = None;
            if self.loading.is_none() {
                let pdf = self.pdf().unwrap();
                let file = pdf.input();
                let number = pdf.number;
                let epoch = self.epoch;
                let tx = self.tx.clone();
                self.loading = Some(Loading::Pdf);
                std::thread::spawn(move || {
                    let result = file.and_then(|file| pdf::rasterize(file, number));
                    let _ = tx.send(Msg::Pdf(epoch, number, result));
                });
            }
            return;
        };
        let pdf = self.pdf().unwrap();
        let ratio = raster.aspect * self.cell_w as f32 / self.cell_h.max(1) as f32;
        let limit = pix::MAX_CELLS;
        let cols = (self.w * pdf.zoom / 100)
            .clamp(1, limit)
            .min(((limit as f32 / ratio) as i32).max(1));
        let rows = ((cols as f32 * ratio).round() as i32).clamp(1, limit);
        let id = self.pix.borrow_mut().next_id();
        self.pdf_id = Some(id);
        pix::transmit_png(&mut self.outbox, &raster.png, id, cols, rows, self.tmux);
        self.out = Some(paint::image_page(id, self.w, cols, rows));
        self.sy = self.sy.clamp(0, self.max_scroll());
        self.sx = self.sx.clamp(0, (cols - self.w).max(0));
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
        if self.pdf().unwrap().number == number {
            match result {
                Ok(raster) => self.pdf_raster = Some(raster),
                Err(error) => {
                    self.status = error;
                    self.set_pdf_view(false);
                    return;
                }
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
        self.pdf_raster = None;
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
        let changed = pdf.number != number;
        self.sy = if bottom { i32::MAX / 2 } else { 0 };
        self.sx = 0;
        if changed {
            self.pdf_mut().number = number;
            self.pdf_raster = None;
            self.render_pdf();
        } else if self.out.is_some() {
            self.sy = self.sy.min(self.max_scroll());
        }
    }

    pub(super) fn pdf_boundary(&mut self, delta: i32) -> bool {
        let Some(pdf) = self.pdf().filter(|pdf| pdf.pixels) else {
            return false;
        };
        if self.out.is_none() {
            return true;
        }
        if delta > 0 && self.sy == self.max_scroll() && pdf.number < pdf.pages {
            self.pdf_jump(pdf.number + 1, false);
        } else if delta < 0 && self.sy == 0 && pdf.number > 1 {
            self.pdf_jump(pdf.number - 1, true);
        } else {
            return false;
        }
        true
    }

    pub(super) fn pdf_key(&mut self, key: KeyCode) -> bool {
        let Some(pdf) = self.pdf() else { return false };
        match key {
            KeyCode::Char('[') => self.pdf_jump(pdf.number.saturating_sub(1).max(1), false),
            KeyCode::Char(']') => self.pdf_jump((pdf.number + 1).min(pdf.pages), false),
            KeyCode::Char('p') => self.mode = Mode::Prompt(Prompt::PdfPage, String::new()),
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
                    if self.out.is_some() {
                        let centered =
                            |pos: i32, size: i32| (pos + size / 2) * zoom / old - size / 2;
                        self.sx = centered(self.sx, self.w);
                        self.sy = centered(self.sy, self.view_h());
                        self.render_pdf();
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

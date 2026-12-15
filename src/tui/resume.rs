use super::{App, Loading};
use crate::page::Page;
use crate::session::{self, PdfPosition, Position};

fn scaled(offset: i32, old: i32, new: i32) -> i32 {
    (offset as f64 * new as f64 / old.max(1) as f64).round() as i32
}

impl App {
    pub(super) fn resume(&mut self) {
        if let Some(saved) = self.saved.clone() {
            self.navigate(saved.url.clone());
            self.restoring = Some(saved);
        }
    }

    // Restore view settings before layout. A saved offset takes precedence
    // over the fragment that originally opened the document.
    pub(super) fn prepare_view(&mut self, page: &mut Page) {
        if self.restoring.as_ref().is_some_and(|p| {
            page.status >= 400 || p.url != page.url || p.pdf.is_some() != page.pdf.is_some()
        }) {
            self.restoring = None;
        }
        if let Some(saved) = &self.restoring {
            self.show_pinned = saved.pinned;
            self.images = self.pix_ok && self.image_override.unwrap_or(saved.images);
            if let (Some(pdf), Some(state)) = (&mut page.pdf, &saved.pdf) {
                pdf.number = state.page.min(pdf.pages);
                pdf.zoom = state.zoom;
                pdf.original_colors = state.original_colors;
                pdf.pixels = self.pix_ok && self.image_override.unwrap_or(state.pixels);
                if pdf.pixels != state.pixels {
                    // Cell offsets cannot be translated between image and text.
                    self.restoring = None;
                }
            }
        } else if let Some(pdf) = &mut page.pdf {
            pdf.pixels = self.images;
        }
        self.pending_anchor = if self.restoring.is_some() {
            None
        } else if let Some(pdf) = &page.pdf {
            (!pdf.pixels).then(|| format!("page={}", pdf.number))
        } else {
            page.url.fragment().map(str::to_owned)
        };
    }

    // In a text PDF, measure from the current page heading. Reflow on
    // earlier pages should not change which page we resume on.
    fn text_bounds(&self) -> (i32, i32) {
        let Some(out) = &self.out else { return (0, 1) };
        let end = out.canvas.rows.len() as i32;
        let Some(pdf) = self.pdf() else {
            return (0, end.max(1));
        };
        let anchor = |n| out.anchors.get(&format!("page={n}")).copied();
        let start = anchor(pdf.number).unwrap_or(0);
        (
            start,
            (anchor(pdf.number + 1).unwrap_or(end) - start).max(1),
        )
    }

    pub(super) fn restore_text(&mut self) {
        let (Some(pos), Some(out)) = (&self.restoring, &self.out) else {
            return;
        };
        let (start, height) = self.text_bounds();
        self.sy = (start + scaled(pos.y, pos.height, height)).clamp(0, self.max_scroll());
        self.sx = scaled(pos.x, pos.width, out.canvas.w).clamp(0, (out.canvas.w - self.w).max(0));
        // Image batches can substantially change the final page height.
        if !matches!(self.loading, Some(Loading::Images(_))) {
            self.restoring = None;
        }
    }

    pub(super) fn restore_pixels(&mut self, width: i32, rows: i32) {
        if let Some(pos) = self.restoring.take() {
            self.sy = scaled(pos.y, pos.height, rows).clamp(0, rows - 1);
            self.sx = scaled(pos.x, pos.width, width);
        }
    }

    pub(super) fn checkpoint(&mut self) -> std::io::Result<()> {
        let (Some(entry), Some(out)) = (self.hist.get(self.cur), &self.out) else {
            return Ok(());
        };
        if !entry.remember
            || self.restoring.is_some()
            || matches!(self.loading, Some(Loading::Page { .. }))
        {
            return Ok(());
        }
        let (origin, height) = if self.pdf_pixels() {
            let Some(rows) = self.strip.page_rows(self.pdf().unwrap().number) else {
                return Ok(());
            };
            (0, rows)
        } else {
            self.text_bounds()
        };
        let pos = Position {
            url: entry.page.url.clone(),
            x: self.sx,
            y: self.sy - origin,
            width: out.canvas.w,
            height,
            images: self.images,
            pinned: self.show_pinned,
            pdf: self.pdf().map(|pdf| PdfPosition {
                page: pdf.number,
                pixels: pdf.pixels,
                zoom: pdf.zoom,
                original_colors: pdf.original_colors,
            }),
        };
        if self.saved.as_ref() != Some(&pos) {
            session::write(&pos)?;
            self.saved = Some(pos);
        }
        Ok(())
    }
}

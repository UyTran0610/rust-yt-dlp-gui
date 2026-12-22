use super::*;

impl App {
    // ------------------------------------------------------------------
    // Panel "Đã tải"
    // ------------------------------------------------------------------

    pub(super) fn history_panel(&mut self, ui: &mut egui::Ui) {
        let lang = self.settings.language;
        let s = lang.strings();
        let pal = self.palette();
        panel_header(ui, |ui| {
            ui.label(RichText::new(s.downloaded).size(16.0).bold_font().color(pal.fg));
            ui.label(
                RichText::new(format!("{} file", self.history.items.len()))
                    .size(SIZE_SECONDARY)
                    .color(pal.muted),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if close_button(ui, 26.0, &pal)
                    .on_hover_text(s.hide_panel_hint)
                    .clicked()
                {
                    self.set_history_hidden(true);
                }
            });
        });

        if self.history.items.is_empty() {
            ui.separator();
            ui.add(
                egui::Label::new(
                    RichText::new(s.history_empty_hint)
                        .size(SIZE_SECONDARY)
                        .color(pal.muted),
                )
                .wrap(),
            );
            return;
        }

        ui.add(
            egui::TextEdit::singleline(&mut self.history_search)
                .desired_width(f32::INFINITY)
                .hint_text(RichText::new(s.search_by_name).color(pal.placeholder)),
        );
        ui.horizontal_wrapped(|ui| {
            if ui.add(pill_button(s.open_library_folder)).clicked() {
                paths::open_dir(&self.output_dir);
            }
            if ui.add(pill_button(s.clear_history))
                .on_hover_text(s.clear_history_hint)
                .clicked()
            {
                self.history_confirm = true;
            }
        });
        ui.separator();

        // Lọc lại chỉ khi ô tìm hoặc history thay đổi, không lowercase toàn bộ 2000 mục mỗi frame.
        let indices: Vec<usize> = match &self.history_filter_cache {
            Some((query, generation, indices))
                if *query == self.history_search && *generation == self.history_generation =>
            {
                indices.clone()
            }
            _ => {
                let indices: Vec<usize> = self
                    .history
                    .items
                    .iter()
                    .enumerate()
                    .filter(|(_, i)| i.matches(&self.history_search))
                    .map(|(idx, _)| idx)
                    .collect();
                self.history_filter_cache = Some((
                    self.history_search.clone(),
                    self.history_generation,
                    indices.clone(),
                ));
                indices
            }
        };
        if indices.is_empty() {
            ui.label(
                RichText::new(s.no_files_found)
                    .size(SIZE_SECONDARY)
                    .color(pal.muted),
            );
            return;
        }

        let now = history::now_secs();
        let mut action = None;
        egui::ScrollArea::vertical()
            .id_salt("history_scroll")
            .auto_shrink([false, false])
            .show_rows(ui, HISTORY_ROW_HEIGHT, indices.len(), |ui, rows| {
                for &idx in &indices[rows] {
                    let item = &self.history.items[idx];
                    ui.push_id(("downloaded", &item.path), |ui| {
                        self.history_row(ui, item, now, &pal, &mut action);
                    });
                }
            });

        match action {
            Some(HistoryAction::Open(path)) => {
                if let Err(e) = history::open_file(&path) {
                    self.notice.set(lang.open_file_failed(e), true);
                }
            }
            Some(HistoryAction::Reveal(path)) => paths::reveal_in_file_manager(&path),
            Some(HistoryAction::SaveAs(path, name)) => self.save_copy(path, &name),
            Some(HistoryAction::Redownload(url)) => {
                // Chỉ thay thẻ cũ khi đợt lấy mới chắc chắn chạy được.
                // Xoá mọi thẻ cùng URL, không chỉ thẻ đã saved: thẻ đã
                // "Tải bản khác" (saved=false) sót lại làm fetch_urls từ chối.
                if self.can_fetch() {
                    self.remove_cards_with_url(&url);
                    self.fetch_urls(vec![url]);
                } else {
                    self.notice.set(s.fetching_wait_retry, false);
                }
            }
            Some(HistoryAction::Remove(path)) => {
                let thumb = self
                    .history
                    .items
                    .iter()
                    .find(|i| i.path == path)
                    .map(|i| i.thumbnail.clone());
                self.update_history(|history| history.remove(&path));
                if let Ok(mut cache) = self.history_exists.lock() {
                    cache.remove(&path);
                }
                if let Some(thumb) = thumb {
                    self.drop_thumbnail(&thumb);
                }
            }
            None => {}
        }
    }

    /// Một mục trong panel "Đã tải", cao đúng `HISTORY_ROW_HEIGHT`.
    fn history_row(
        &self,
        ui: &mut egui::Ui,
        item: &DownloadedItem,
        now: u64,
        pal: &Palette,
        action: &mut Option<HistoryAction>,
    ) {
        let lang = self.settings.language;
        let s = lang.strings();
        let (rect, _) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), HISTORY_ROW_HEIGHT),
            egui::Sense::hover(),
        );
        ui.painter().rect(
            rect,
            10.0,
            pal.bg,
            Stroke::new(1.0, pal.border),
            egui::StrokeKind::Inside,
        );
        let mut row = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect.shrink2(Vec2::new(10.0, 12.0)))
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        let ui = &mut row;
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 4.0);
        let exists = self.history_file_exists(&item.path);

        ui.horizontal(|ui| {
            let bytes = self
                .thumbs
                .lock()
                .ok()
                .and_then(|mut t| t.get_touch(&item.thumbnail));
            match bytes {
                Some(bytes) => {
                    let uri = thumb_uri(&item.thumbnail);
                    ui.add(
                        egui::Image::from_bytes(uri, bytes)
                            .fit_to_exact_size(HISTORY_THUMB_SIZE)
                            .corner_radius(6.0),
                    );
                }
                None => {
                    self.ensure_thumbnail(&item.thumbnail);
                    let (thumb, _) =
                        ui.allocate_exact_size(HISTORY_THUMB_SIZE, egui::Sense::hover());
                    ui.painter().rect_filled(thumb, 6.0, pal.accent_soft);
                    ui.painter().text(
                        thumb.center(),
                        egui::Align2::CENTER_CENTER,
                        if item.audio { "♪" } else { "▶" },
                        egui::FontId::proportional(18.0),
                        pal.accent,
                    );
                }
            }
            ui.vertical(|ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(&item.title)
                            .size(13.0)
                            .bold_font()
                            .color(pal.fg),
                    )
                    .truncate(),
                )
                .on_hover_text(item.path.display().to_string());
                let (meta, color) = if exists {
                    let mut parts = vec![item.format_label()];
                    if item.size_bytes > 0 {
                        parts.push(format_bytes_short(item.size_bytes as f64));
                    }
                    parts.push(history::age_label(now, item.finished_at, lang));
                    parts.retain(|p| !p.is_empty());
                    (parts.join(" · "), pal.muted)
                } else {
                    (s.file_missing.to_string(), pal.error)
                };
                ui.add(
                    egui::Label::new(RichText::new(meta).size(12.0).color(color)).truncate(),
                );
            });
        });

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if exists {
                if ui.add(pill_button(s.open_file)).clicked() {
                    *action = Some(HistoryAction::Open(item.path.clone()));
                }
                if ui.add(pill_button(s.folder)).clicked() {
                    *action = Some(HistoryAction::Reveal(item.path.clone()));
                }
            } else if ui.add(pill_button(s.redownload)).clicked() {
                *action = Some(HistoryAction::Redownload(item.url.clone()));
            }
            let more = pill_button(s.more);
            egui::containers::menu::MenuButton::from_button(more).ui(ui, |ui| {
                if exists {
                    if ui.button(s.save_as).clicked() {
                        *action = Some(HistoryAction::SaveAs(item.path.clone(), item.file_name()));
                        ui.close();
                    }
                    if ui.button(s.redownload).clicked() {
                        *action = Some(HistoryAction::Redownload(item.url.clone()));
                        ui.close();
                    }
                }
                if ui.button(s.copy_link).clicked() {
                    ui.ctx().copy_text(item.url.clone());
                    ui.close();
                }
                if ui
                    .button(s.remove_from_list)
                    .on_hover_text(s.file_kept_hint)
                    .clicked()
                {
                    *action = Some(HistoryAction::Remove(item.path.clone()));
                    ui.close();
                }
            });
        });
    }

}

use super::*;

/// Cột tên rộng cố định để trạng thái của ba công cụ thẳng hàng.
const TOOL_NAME_WIDTH: f32 = 76.0;
const TOOL_ROW_HEIGHT: f32 = 28.0;
/// "JavaScript runtime" không vừa cột tên.
const JS_ROW_NAME: &str = "JS runtime";

/// Một hàng công cụ: tên · trạng thái · nút. `action` là (nút, bật/tắt, tooltip).
/// Trả về `true` khi nút được bấm.
fn tool_row(
    ui: &mut egui::Ui,
    name: &str,
    path: Option<&Path>,
    status: RichText,
    busy: bool,
    action: Option<(egui::Button<'_>, bool, String)>,
    pal: &Palette,
) -> bool {
    let mut clicked = false;
    let size = egui::vec2(ui.available_width(), TOOL_ROW_HEIGHT);
    // Xếp từ phải sang: nút lấy đủ chỗ trước, trạng thái bị cắt nếu thiếu.
    let layout = egui::Layout::right_to_left(egui::Align::Center);
    ui.allocate_ui_with_layout(size, layout, |ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.spacing_mut().button_padding = egui::vec2(9.0, 4.0);
        if let Some((button, enabled, tip)) = action {
            let button = button.wrap_mode(egui::TextWrapMode::Extend);
            clicked = ui.add_enabled(enabled, button).on_hover_text(tip).clicked();
        }
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            let name_size = egui::vec2(TOOL_NAME_WIDTH, TOOL_ROW_HEIGHT);
            let layout = egui::Layout::left_to_right(egui::Align::Center);
            let resp = ui
                .allocate_ui_with_layout(name_size, layout, |ui| {
                    ui.set_min_width(TOOL_NAME_WIDTH);
                    let text = RichText::new(name).size(13.0).bold_font().color(pal.fg);
                    ui.add(egui::Label::new(text).truncate())
                })
                .inner;
            if let Some(p) = path {
                resp.on_hover_text(p.display().to_string());
            }
            if busy && motion_enabled(ui) {
                ui.add(egui::Spinner::new().size(12.0));
            }
            ui.add(egui::Label::new(status).truncate());
        });
    });
    clicked
}

/// Dòng giải thích dưới một hàng công cụ.
fn tool_note(ui: &mut egui::Ui, text: impl Into<String>, color: Color32) {
    ui.label(RichText::new(text).color(color).size(SIZE_SECONDARY));
}

/// Nhãn trong "Nâng cao": không đậm để không ngang cấp với tên công cụ.
fn advanced_label(ui: &mut egui::Ui, text: &str, pal: &Palette) {
    ui.add_space(10.0);
    ui.label(RichText::new(text).color(pal.fg).size(SIZE_SECONDARY));
}

impl App {
    // ------------------------------------------------------------------
    // Panel Cài đặt
    // ------------------------------------------------------------------

    /// Một công cụ trong panel Cài đặt: hàng tóm tắt, bên dưới chỉ hiện những
    /// gì cần chú ý. Nút cập nhật chỉ hiện khi thật sự có bản mới.
    fn tool_section(&mut self, ui: &mut egui::Ui, tool: Tool, pal: &Palette) {
        let lang = self.settings.language;
        let s = lang.strings();
        let (name, status, version, path, update) = {
            let Ok(mut t) = self.tools.lock() else {
                return;
            };
            let p = tool_parts(&mut t, tool);
            (
                tool.name(),
                p.status.clone(),
                p.version.clone(),
                p.path.clone(),
                p.update.clone(),
            )
        };

        // App chỉ cài/cập nhật được Deno, không cài được Node.js.
        let node_only = tool == Tool::Js && self.settings.js_runtime == JsRuntimeChoice::Node;
        // Đã đặt đường dẫn riêng thì nút cài bản quản lý là vô ích (xem
        // `has_custom_tool_path`) — hiện gợi ý thay cho nút.
        let custom_path =
            has_custom_tool_path(tool, &self.settings.ytdlp_path, &self.settings.ffmpeg_path);
        let custom_missing = custom_tool_path_missing(
            tool,
            &self.settings.ytdlp_path,
            &self.settings.ffmpeg_path,
            path.as_deref(),
        );
        let other_runtime = tool == Tool::Js
            && !matches!(
                self.tools.lock().ok().and_then(|t| t.js_kind),
                Some(jsruntime::JsRuntimeKind::Deno)
            );

        let (text, color) = match &status {
            ToolStatus::Ready => (
                format!("✓ {}", version.as_deref().unwrap_or(s.installed)),
                pal.success,
            ),
            ToolStatus::Working(done, total) if *total > 0 => (
                format!("{}%", (done.saturating_mul(100) / total).min(100)),
                pal.accent,
            ),
            ToolStatus::Working(_, _) => (s.tool_downloading.to_string(), pal.accent),
            ToolStatus::Missing if custom_path && !custom_missing => {
                (format!("! {}", s.tool_unchecked), pal.error)
            }
            ToolStatus::Missing => (format!("! {}", s.tool_missing), pal.error),
            ToolStatus::Failed(_) => (format!("! {}", s.tool_error), pal.error),
            ToolStatus::Unknown => (s.checking.to_string(), pal.muted),
        };

        // Nút trên hàng; `install` phân biệt cài/cập nhật với kiểm tra bản mới.
        let mut install = false;
        let action = match &status {
            ToolStatus::Unknown | ToolStatus::Working(_, _) => None,
            ToolStatus::Missing if node_only => None,
            ToolStatus::Missing | ToolStatus::Failed(_) if custom_path => None,
            ToolStatus::Missing => {
                install = true;
                let label = if tool == Tool::Js {
                    s.download_deno.to_string()
                } else {
                    lang.download_named(name)
                };
                Some((primary_button(&label, pal), true, label))
            }
            ToolStatus::Failed(_) => {
                install = true;
                Some((
                    primary_button(s.retry, pal),
                    true,
                    s.retry_download_tool.to_string(),
                ))
            }
            ToolStatus::Ready if other_runtime || custom_path => None,
            ToolStatus::Ready => Some(match &update {
                UpdateCheck::Checking => (
                    secondary_button(s.check_short, pal),
                    false,
                    s.checking.to_string(),
                ),
                UpdateCheck::Available(v) => {
                    install = true;
                    (primary_button(s.update_short, pal), true, lang.update_to(v))
                }
                _ => (
                    secondary_button(s.check_short, pal),
                    true,
                    s.check_updates.to_string(),
                ),
            }),
        };

        let busy = matches!(status, ToolStatus::Unknown)
            || (matches!(status, ToolStatus::Ready) && update == UpdateCheck::Checking);
        let row_name = if tool == Tool::Js { JS_ROW_NAME } else { name };
        let clicked = tool_row(
            ui,
            row_name,
            path.as_deref(),
            RichText::new(text).color(color).size(SIZE_SECONDARY),
            busy,
            action,
            pal,
        );

        let mut probe_custom = false;
        match &status {
            ToolStatus::Unknown => {}
            ToolStatus::Working(done, total) => {
                let pct = if *total > 0 {
                    tool_note(
                        ui,
                        lang.downloading_tool_progress(
                            name,
                            format_bytes(*done as f64),
                            format_bytes(*total as f64),
                        ),
                        pal.muted,
                    );
                    (*done as f32 / *total as f32).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let shown = ui.ctx().animate_value_with_time(
                    egui::Id::unique(("tool_pct", name)),
                    pct,
                    motion_time(ui, 0.35),
                );
                let mut bar = egui::ProgressBar::new(shown)
                    .fill(pal.accent)
                    .desired_height(8.0);
                if *total == 0 {
                    bar = bar.animate(motion_enabled(ui));
                }
                ui.add(bar);
            }
            ToolStatus::Missing if node_only => tool_note(ui, s.node_missing_hint, pal.error),
            ToolStatus::Missing | ToolStatus::Failed(_) => {
                if let ToolStatus::Failed(e) = &status {
                    tool_note(ui, lang.error_with(e), pal.error);
                } else if !custom_path {
                    tool_note(ui, tool.missing_hint(lang), pal.muted);
                }
                if custom_path {
                    tool_note(
                        ui,
                        if custom_missing {
                            s.custom_path_missing_hint
                        } else {
                            s.custom_path_used_hint
                        },
                        pal.muted,
                    );
                    probe_custom = ui.add(secondary_button(s.check_path, pal)).clicked();
                }
            }
            ToolStatus::Ready if other_runtime => {}
            ToolStatus::Ready if custom_path => tool_note(
                ui,
                if custom_missing {
                    s.custom_path_missing_found_hint
                } else {
                    s.custom_path_used_manual_hint
                },
                pal.muted,
            ),
            ToolStatus::Ready => match &update {
                UpdateCheck::UpToDate => tool_note(ui, s.up_to_date, pal.success),
                UpdateCheck::Available(v) => {
                    tool_note(ui, format!("{} ({v})", s.new_version_hint), pal.accent)
                }
                UpdateCheck::Failed(e) => {
                    tool_note(ui, lang.update_check_failed(e), pal.error)
                }
                UpdateCheck::Idle | UpdateCheck::Checking => {}
            },
        }

        if clicked {
            if !install {
                self.check_update(tool);
            } else {
                match tool {
                    Tool::Ytdlp => self.update_ytdlp(),
                    Tool::Ffmpeg => self.install_ffmpeg(),
                    Tool::Js => self.install_js_runtime(),
                }
            }
        }
        if probe_custom {
            self.probe_custom_tool(tool);
        }
    }

    /// Panel Cài đặt: tiêu đề cố định ở trên, các nhóm cuộn bên dưới.
    ///
    /// Thứ tự nhóm đi từ việc người dùng hay chỉnh nhất (nơi lưu, định dạng,
    /// playlist) tới việc ít khi đụng tới (mạng, công cụ, giao diện). Mỗi nhóm là
    /// một hàm riêng để dễ đổi chỗ hoặc thêm cài đặt mới.
    pub(super) fn side_panel(&mut self, ui: &mut egui::Ui) {
        let lang = self.settings.language;
        let s = lang.strings();
        let pal = self.palette();
        // Panel hẹp (SETTINGS_WIDTH) nên mọi nhãn phải xuống dòng.
        //
        // Nếu không, một nhãn dài (ví dụ "Bản tải cho Windows khoảng 114 MB…")
        // sẽ tràn ra ngoài mép phải của panel. egui cỡ khung theo vùng nội
        // dung thực sự dùng, nên khung panel bị kéo giãn sang phải, cửa sổ
        // hiển thị bị cắt và người dùng chỉ thấy phần đuôi của chữ.
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);

        // Tiêu đề nằm ngoài vùng cuộn: nút đóng luôn thấy được dù đang cuộn xuống cuối.
        panel_header(ui, |ui| {
            ui.label(RichText::new(s.settings_title).size(16.0).bold_font().color(pal.fg));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if close_button(ui, 26.0, &pal).on_hover_text(s.close_esc).clicked() {
                    self.show_settings = false;
                }
            });
        });
        // Khoảng cách tới đường kẻ gần bằng lề trên, để tiêu đề nằm giữa.
        ui.add(egui::Separator::default().spacing(1.0));

        let js_before = self.settings.js_runtime;
        let mut delta = SettingsDelta::default();

        // Bọc trong vùng cuộn dọc để nội dung không bị cắt khi cửa sổ thấp.
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                self.settings_downloads(ui, &pal, &mut delta);
                self.settings_playlist(ui, &pal, &mut delta);
                self.settings_subtitles(ui, &pal, &mut delta);
                self.settings_cutting(ui, &pal, &mut delta);
                self.settings_network(ui, &pal, &mut delta);
                self.settings_tools(ui, &pal, &mut delta);
                self.settings_appearance(ui, &pal);

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(6.0);

                // --- Thông tin kỹ thuật ---
                ui.collapsing(s.technical_info, |ui| {
                    ui.label(
                        RichText::new(format!("{}{}", s.settings_path_prefix, paths::settings_file().display()))
                            .color(pal.muted)
                            .size(SIZE_SECONDARY),
                    );
                    ui.label(
                        RichText::new(format!("{}{}", s.tools_path_prefix, paths::tools_dir().display()))
                            .color(pal.muted)
                            .size(SIZE_SECONDARY),
                    );
                    ui.label(
                        RichText::new(format!("{}{}", s.app_version_prefix, env!("CARGO_PKG_VERSION")))
                            .color(pal.muted)
                            .size(SIZE_SECONDARY),
                    );
                });
            });

        if delta.changed {
            self.save_settings();
            self.apply_download_options();
            if self.settings.js_runtime != js_before {
                self.refresh_js_runtime();
            }
        }
        if delta.codec_changed {
            self.refresh_cards_for_new_codec();
        }
        if delta.tools_changed {
            // Đường dẫn công cụ hoặc kênh cập nhật đã đổi → dò lại.
            self.resolve_tools();
        }
    }

    /// Nhóm 1 — Nơi lưu & định dạng: thư mục, tên file, video, âm thanh.
    fn settings_downloads(&mut self, ui: &mut egui::Ui, pal: &Palette, d: &mut SettingsDelta) {
        let lang = self.settings.language;
        let s = lang.strings();
        settings_section(ui, s.section_storage, pal.fg, true, None, |ui| {
            setting_label(ui, s.save_files_to, pal);
            path_line(ui, &self.output_dir, pal);
            ui.horizontal(|ui| {
                if ui.button(s.choose_folder).clicked() {
                    // Dialog ở luồng nền; `apply_dialog_results` áp dụng
                    // thư mục mới trên luồng UI khi có kết quả.
                    let start = match self.dialogs.lock() {
                        Ok(mut dialogs) if !dialogs.output_busy => {
                            dialogs.output_busy = true;
                            true
                        }
                        _ => false,
                    };
                    if start {
                        let dialogs = Arc::clone(&self.dialogs);
                        let rt = Arc::clone(&self.rt);
                        let ctx = self.egui_ctx.clone();
                        let dir = self.output_dir.clone();
                        self.rt.spawn(async move {
                            let picked = rt
                                .spawn_blocking(move || {
                                    rfd::FileDialog::new().set_directory(&dir).pick_folder()
                                })
                                .await
                                .ok()
                                .flatten();
                            if let Ok(mut slot) = dialogs.lock() {
                                slot.output_busy = false;
                                if picked.is_some() {
                                    slot.output_dir = picked;
                                }
                            }
                            ctx.request_repaint();
                        });
                    }
                }
                if ui.button(s.open_folder).clicked() {
                    paths::open_dir(&self.output_dir);
                }
            });

            setting_label(ui, s.filename_template_label, pal);
            // Để trống = dùng mẫu mặc định. Trước đây ô luôn điền sẵn mẫu mặc
            // định nên không phân biệt được với giá trị người dùng nhập.
            let mut template = self.settings.filename_template.clone().unwrap_or_default();
            if template.trim() == crate::download::DEFAULT_FILENAME_TEMPLATE {
                template.clear();
            }
            let resp = ui.add(
                egui::TextEdit::singleline(&mut template)
                    .desired_width(f32::INFINITY)
                    .hint_text(example_hint(crate::download::DEFAULT_FILENAME_TEMPLATE, pal, lang)),
            );
            if resp.changed() {
                self.settings.filename_template = Some(template);
            }
            // Ngoài khối `changed()`: changed và lost_focus không bao giờ
            // cùng đúng một frame. Chỉ ghi đĩa khi rời ô nhập.
            d.changed |= resp.lost_focus();
            setting_hint(ui, s.filename_template_hint, pal);

            setting_label(ui, s.video_priority_label, pal);
            let new_codec = enum_combo(
                ui,
                "video_codec",
                self.settings.video_codec,
                &VideoCodec::all(),
                |c| c.label(lang),
            );
            if let Some(c) = new_codec {
                self.settings.video_codec = c;
                d.changed = true;
                d.codec_changed = true;
            }
            setting_hint(ui, s.video_codec_hint, pal);

            setting_label(ui, s.video_container_label, pal);
            let new_container = enum_combo(
                ui,
                "video_container",
                self.settings.video_container,
                &VideoContainer::all(),
                |c| c.label(lang),
            );
            if let Some(c) = new_container {
                self.settings.video_container = c;
                d.changed = true;
            }
            setting_hint(ui, s.video_container_hint, pal);

            setting_label(ui, s.audio_format_label, pal);
            let new_audio = enum_combo(
                ui,
                "audio_format",
                self.settings.audio_format,
                &AudioFormat::all(),
                |f| f.label(lang),
            );
            if let Some(f) = new_audio {
                self.settings.audio_format = f;
                d.changed = true;
            }
            setting_hint(ui, s.audio_button_hint, pal);
            // Chất lượng chỉ có ý nghĩa với MP3.
            if self.settings.audio_format == AudioFormat::Mp3 {
                setting_label(ui, s.mp3_quality_label, pal);
                let new_quality = enum_combo(
                    ui,
                    "mp3_quality",
                    self.settings.mp3_quality,
                    &Mp3Quality::all(),
                    |q| q.label(lang),
                );
                if let Some(q) = new_quality {
                    self.settings.mp3_quality = q;
                    d.changed = true;
                }
            }
        });
    }

    /// Nhóm 2 — Playlist, kênh và livestream.
    fn settings_playlist(&mut self, ui: &mut egui::Ui, pal: &Palette, d: &mut SettingsDelta) {
        let lang = self.settings.language;
        let s = lang.strings();
        settings_section(ui, "Playlist & livestream", pal.fg, false, None, |ui| {
            setting_label(ui, s.playlist_link_label, pal);
            let new_playlist = enum_combo(
                ui,
                "playlist_mode",
                self.settings.playlist_mode,
                &PlaylistMode::all(),
                |m| m.label(lang),
            );
            if let Some(m) = new_playlist {
                self.settings.playlist_mode = m;
                d.changed = true;
            }
            setting_hint(ui, s.playlist_auto_hint, pal);

            setting_label(ui, s.playlist_video_limit_label, pal);
            let mut limit = self.settings.effective_playlist_video_limit();
            let resp = ui.add(
                egui::DragValue::new(&mut limit)
                    .range(1..=MAX_PLAYLIST_VIDEO_LIMIT)
                    .min_size(egui::Vec2::new(
                        ui.available_width(),
                        ui.spacing().interact_size.y,
                    )),
            );
            if resp.changed() {
                self.settings.playlist_video_limit = Some(limit);
            }
            // Ngoài khối `changed()`: chỉ ghi đĩa khi thả chuột/rời ô,
            // tránh ghi `settings.json` mỗi frame lúc kéo.
            d.changed |= resp.drag_stopped() || resp.lost_focus();
            setting_hint(ui, s.playlist_video_limit_hint, pal);

            ui.add_space(10.0);
            d.changed |= checkbox(
                ui,
                &mut self.settings.download_archive,
                s.skip_downloaded_label,
                pal,
            )
            .changed();
            setting_hint(ui, s.skip_downloaded_hint, pal);

            setting_label(ui, s.video_filters_label, pal);
            d.changed |=
                opt_text_field(ui, &mut self.settings.match_filters, "!is_live", pal, lang).lost_focus();
            setting_hint(ui, s.video_filters_hint, pal);

            setting_label(ui, "Livestream", pal);
            d.changed |= checkbox(
                ui,
                &mut self.settings.live_from_start,
                s.live_from_start,
                pal,
            )
            .changed();
            d.changed |= checkbox(
                ui,
                &mut self.settings.wait_for_video,
                s.wait_for_video_label,
                pal,
            )
            .changed();
            setting_hint(ui, s.live_from_start_hint, pal);
        });
    }

    /// Nhóm 3 — Phụ đề và thông tin nhúng vào file. Tuỳ chọn phụ đề chi tiết
    /// chỉ hiện khi đã bật nhúng hoặc lưu phụ đề.
    fn settings_subtitles(&mut self, ui: &mut egui::Ui, pal: &Palette, d: &mut SettingsDelta) {
        let lang = self.settings.language;
        let s = lang.strings();
        settings_section(ui, s.subs_section, pal.fg, false, None, |ui| {
            d.changed |= checkbox(
                ui,
                &mut self.settings.embed_subtitles,
                s.embed_subs,
                pal,
            )
            .changed();
            d.changed |= checkbox(
                ui,
                &mut self.settings.subtitle_separate,
                s.subs_separate,
                pal,
            )
            .changed();

            if self.settings.embed_subtitles || self.settings.subtitle_separate {
                d.changed |= checkbox(
                    ui,
                    &mut self.settings.subtitle_auto,
                    s.auto_subs,
                    pal,
                )
                .changed();

                setting_label(ui, s.subtitle_langs_label, pal);
                d.changed |=
                    opt_text_field(ui, &mut self.settings.subtitle_langs, "vi,en.*", pal, lang).lost_focus();
                setting_hint(ui, s.subtitle_langs_hint, pal);

                setting_label(ui, s.convert_subs_label, pal);
                d.changed |=
                    opt_text_field(ui, &mut self.settings.convert_subs, "srt", pal, lang).lost_focus();
                setting_hint(ui, s.convert_subs_hint, pal);
            }

            setting_label(ui, s.side_info_label, pal);
            d.changed |= checkbox(
                ui,
                &mut self.settings.embed_thumbnail,
                s.embed_thumbnail,
                pal,
            )
            .changed();
            d.changed |= checkbox(
                ui,
                &mut self.settings.embed_metadata,
                s.embed_metadata,
                pal,
            )
            .changed();
        });
    }

    /// Nhóm 4 — Cắt đoạn: quảng cáo SponsorBlock, một đoạn thời gian, chapter.
    fn settings_cutting(&mut self, ui: &mut egui::Ui, pal: &Palette, d: &mut SettingsDelta) {
        let lang = self.settings.language;
        let s = lang.strings();
        settings_section(ui, s.clip_section, pal.fg, false, None, |ui| {
            setting_label(ui, s.sponsorblock_label, pal);
            let new_sb = enum_combo(
                ui,
                "sponsorblock",
                self.settings.sponsorblock,
                &SponsorBlockMode::all(),
                |m| m.label(lang),
            );
            if let Some(m) = new_sb {
                self.settings.sponsorblock = m;
                d.changed = true;
            }
            setting_hint(ui, s.sponsorblock_hint, pal);

            if self.settings.sponsorblock != SponsorBlockMode::Off {
                setting_label(ui, s.sponsorblock_cats_label, pal);
                d.changed |= opt_text_field(
                    ui,
                    &mut self.settings.sponsorblock_categories,
                    "sponsor,intro,outro",
                    pal,
                    lang,
                )
                .lost_focus();
                setting_hint(ui, s.sponsorblock_cats_hint, pal);
            }

            setting_label(ui, s.download_section_label, pal);
            d.changed |=
                opt_text_field(ui, &mut self.settings.download_sections, "*01:20-03:45", pal, lang)
                    .lost_focus();
            setting_hint(ui, s.download_section_hint, pal);

            setting_label(
                ui,
                match lang {
                    Lang::Vi => "Chương",
                    Lang::En => "Chapter",
                },
                pal,
            );
            d.changed |= checkbox(
                ui,
                &mut self.settings.embed_chapters,
                s.keep_chapters,
                pal,
            )
            .changed();
            d.changed |= checkbox(
                ui,
                &mut self.settings.split_chapters,
                s.split_chapters,
                pal,
            )
            .changed();
        });
    }

    /// Nhóm 5 — Mạng và đăng nhập: cookie, proxy, tốc độ, số luồng.
    fn settings_network(&mut self, ui: &mut egui::Ui, pal: &Palette, d: &mut SettingsDelta) {
        let lang = self.settings.language;
        let s = lang.strings();
        settings_section(ui, s.network_section, pal.fg, false, None, |ui| {
            setting_label(ui, s.browser_cookies_label, pal);
            let new_cookie = enum_combo(
                ui,
                "cookie_source",
                self.settings.cookie_source,
                &CookieSource::all(),
                |c| c.label(lang),
            );
            if let Some(c) = new_cookie {
                self.settings.cookie_source = c;
                d.changed = true;
            }
            setting_hint(ui, s.browser_cookies_hint, pal);

            setting_label(ui, s.or_cookies_file, pal);
            let edit = path_field(
                ui,
                &mut self.settings.cookies_file,
                "cookies_file",
                match lang {
                    crate::i18n::Lang::Vi => r"C:\Users\ten\cookies.txt",
                    crate::i18n::Lang::En => r"C:\Users\name\cookies.txt",
                },
                "cookies.txt",
                &["txt"],
                pal,
                &self.dialogs,
                &self.rt,
                &self.egui_ctx,
                lang,
            );
            d.changed |= edit.committed;
            setting_hint(ui, s.cookies_file_hint, pal);

            setting_label(ui, "Proxy", pal);
            d.changed |=
                opt_text_field(ui, &mut self.settings.proxy, "socks5://127.0.0.1:1080", pal, lang)
                    .lost_focus();
            setting_hint(ui, s.proxy_hint, pal);

            setting_label(ui, s.rate_limit_label, pal);
            d.changed |=
                opt_text_field(ui, &mut self.settings.rate_limit, "2M", pal, lang).lost_focus();
            setting_hint(ui, s.rate_limit_hint, pal);

            setting_label(ui, s.extra_args_label, pal);
            d.changed |= opt_text_field(
                ui,
                &mut self.settings.extra_ytdlp_args,
                "--impersonate chrome",
                pal,
                lang,
            )
            .lost_focus();
            setting_hint(ui, s.extra_args_hint, pal);

            setting_label(ui, s.concurrent_fragments_label, pal);
            // 0 (mặc định) đã là 1 mảnh nên không liệt kê thêm lựa chọn "1".
            const FRAGMENT_OPTIONS: [u32; 4] = [0, 2, 4, 8];
            let fragment_label = |n: u32| {
                if n == 0 {
                    s.fragments_default.to_string()
                } else {
                    lang.fragments_count(n)
                }
            };
            let current_frag = self.settings.concurrent_fragments;
            let mut new_frag = None;
            egui::ComboBox::from_id_salt("concurrent_fragments")
                .width(ui.available_width())
                .selected_text(fragment_label(current_frag))
                .show_ui(ui, |ui| {
                    for n in FRAGMENT_OPTIONS {
                        if ui
                            .selectable_label(n == current_frag, fragment_label(n))
                            .clicked()
                        {
                            new_frag = Some(n);
                        }
                    }
                });
            if let Some(n) = new_frag {
                self.settings.concurrent_fragments = n;
                d.changed = true;
            }
            setting_hint(ui, s.concurrent_fragments_hint, pal);
        });
    }

    /// Ghi nhận thao tác trên ô đường dẫn công cụ: chỉ dò lại công cụ khi giá
    /// trị thật sự đã đổi (rời ô nhập mà không sửa gì thì không làm gì cả).
    fn track_tool_path(&mut self, edit: PathEdit, d: &mut SettingsDelta) {
        if edit.changed {
            self.tool_path_dirty = true;
        }
        if edit.committed && self.tool_path_dirty {
            self.tool_path_dirty = false;
            d.changed = true;
            d.tools_changed = true;
        }
    }

    /// Nhóm 6 — Công cụ và cập nhật (yt-dlp, ffmpeg, JavaScript runtime).
    fn settings_tools(&mut self, ui: &mut egui::Ui, pal: &Palette, d: &mut SettingsDelta) {
        let lang = self.settings.language;
        let s = lang.strings();
        // Lỗi đường dẫn riêng/Node chỉ sửa được trong "Nâng cao" bên dưới.
        let custom_ytdlp = has_custom_tool_path(
            Tool::Ytdlp,
            &self.settings.ytdlp_path,
            &self.settings.ffmpeg_path,
        );
        let custom_ffmpeg = has_custom_tool_path(
            Tool::Ffmpeg,
            &self.settings.ytdlp_path,
            &self.settings.ffmpeg_path,
        );
        let node_selected = self.settings.js_runtime == JsRuntimeChoice::Node;
        let (tools_missing, ffmpeg_missing, advanced_forced) = self
            .tools
            .lock()
            .map(|t| {
                (
                    matches!(&t.ytdlp_status, ToolStatus::Missing | ToolStatus::Failed(_))
                        || matches!(&t.ffmpeg_status, ToolStatus::Missing | ToolStatus::Failed(_)),
                    t.ffmpeg_path.is_none(),
                    (custom_ytdlp && t.ytdlp_status == ToolStatus::Missing)
                        || (custom_ffmpeg && t.ffmpeg_status == ToolStatus::Missing)
                        || (node_selected && t.js_status == ToolStatus::Missing),
                )
            })
            .unwrap_or((false, false, false));
        // Thiếu công cụ thì tự mở nhóm này MỘT lần để người dùng thấy nút tải;
        // sau đó người dùng vẫn đóng lại được (trước đây bị ép mở mãi).
        let force_open = if tools_missing && !self.tools_auto_opened {
            self.tools_auto_opened = true;
            Some(true)
        } else {
            None
        };
        if !tools_missing {
            self.tools_auto_opened = false;
        }
        let title_color = if tools_missing { pal.error } else { pal.fg };

        settings_section(ui, s.tools_section, title_color, false, force_open, |ui| {
            self.tool_section(ui, Tool::Ytdlp, pal);
            ui.separator();

            self.tool_section(ui, Tool::Ffmpeg, pal);
            if ffmpeg_missing {
                setting_hint(
                    ui,
                    lang.ffmpeg_windows_size_hint(ffmpeg::WINDOWS_BUILD_SIZE_MB),
                    pal,
                );
            }
            ui.separator();

            if self.settings.js_runtime == JsRuntimeChoice::None {
                let off = RichText::new(s.tool_off)
                    .color(pal.muted)
                    .size(SIZE_SECONDARY);
                tool_row(ui, JS_ROW_NAME, None, off, false, None, pal);
                setting_hint(ui, s.js_disabled_hint, pal);
            } else {
                self.tool_section(ui, Tool::Js, pal);
            }

            // Khoảng hở lớn hơn giữa các hàng, kẻo "Nâng cao" bị hiểu là của riêng JS runtime.
            ui.add_space(10.0);
            ui.separator();
            ui.add_space(4.0);
            egui::CollapsingHeader::new(RichText::new(s.advanced).color(pal.muted))
                // Id cố định để đổi ngôn ngữ không làm mục tự đóng.
                .id_salt("tools_advanced")
                .open(if advanced_forced { Some(true) } else { None })
                .show(ui, |ui| self.tools_advanced(ui, pal, d));
        });
    }

    /// Phần ít khi đụng tới: kênh cập nhật, đường dẫn riêng, runtime, nguồn.
    fn tools_advanced(&mut self, ui: &mut egui::Ui, pal: &Palette, d: &mut SettingsDelta) {
        let lang = self.settings.language;
        let s = lang.strings();
        let (ytdlp_path, ffmpeg_path, js_path) = self
            .tools
            .lock()
            .map(|t| (t.ytdlp_path.clone(), t.ffmpeg_path.clone(), t.js_path.clone()))
            .unwrap_or_default();

        setting_hint(ui, s.tools_intro_hint, pal);

        advanced_label(ui, s.ytdlp_channel_label, pal);
        let new_channel = enum_combo(
            ui,
            "update_channel",
            self.settings.update_channel,
            &UpdateChannel::all(),
            |c| c.label(lang),
        );
        if let Some(c) = new_channel {
            self.settings.update_channel = c;
            // Ép kiểm tra kênh mới ngay: nếu không, chặn 24 giờ trong
            // resolve_tools giữ nguyên trạng thái cập nhật của kênh cũ.
            self.settings.last_update_check_at = 0;
            if let Ok(mut t) = self.tools.lock() {
                t.ytdlp_update = UpdateCheck::Idle;
                // Không để mốc của đợt kiểm tra kênh cũ sống lại qua sync.
                t.ytdlp_last_check_at = 0;
            }
            d.changed = true;
            d.tools_changed = true;
        }
        setting_hint(ui, s.ytdlp_channel_hint, pal);

        advanced_label(ui, s.custom_ytdlp_path_label, pal);
        let edit = path_field(
            ui,
            &mut self.settings.ytdlp_path,
            "ytdlp_path",
            "yt-dlp.exe",
            "yt-dlp",
            EXE_EXT,
            pal,
            &self.dialogs,
            &self.rt,
            &self.egui_ctx,
            lang,
        );
        self.track_tool_path(edit, d);
        setting_hint(ui, s.empty_auto_hint, pal);
        if let Some(p) = &ytdlp_path {
            path_line(ui, p, pal);
            setting_hint(
                ui,
                lang.tool_source(
                    ytdlp::source_label(p),
                    ytdlp::repo_label(self.settings.update_channel),
                ),
                pal,
            );
        }

        advanced_label(ui, s.custom_ffmpeg_path_label, pal);
        let edit = path_field(
            ui,
            &mut self.settings.ffmpeg_path,
            "ffmpeg_path",
            "ffmpeg.exe",
            "ffmpeg",
            EXE_EXT,
            pal,
            &self.dialogs,
            &self.rt,
            &self.egui_ctx,
            lang,
        );
        self.track_tool_path(edit, d);
        setting_hint(ui, s.empty_auto_hint, pal);
        if let Some(p) = &ffmpeg_path {
            path_line(ui, p, pal);
        }

        advanced_label(ui, s.js_runtime_label, pal);
        let new_js = enum_combo(
            ui,
            "js_runtime",
            self.settings.js_runtime,
            &JsRuntimeChoice::all(),
            |c| c.label(lang),
        );
        if let Some(c) = new_js {
            self.settings.js_runtime = c;
            d.changed = true;
        }
        if self.settings.js_runtime != JsRuntimeChoice::None {
            setting_hint(ui, s.js_auto_hint, pal);
            if let Some(p) = &js_path {
                path_line(ui, p, pal);
            }
        }
    }

    /// Nhóm 7 — Giao diện: chế độ sáng/tối, cỡ chữ, hiệu ứng.
    fn settings_appearance(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        let lang = self.settings.language;
        let s = lang.strings();
        settings_section(ui, s.appearance_section, pal.fg, false, None, |ui| {
            setting_label(ui, s.theme_label, pal);
            let new_theme = enum_combo(ui, "theme", self.theme, &ThemeMode::all(), |t| t.label(lang));
            if let Some(t) = new_theme {
                self.set_theme(t, ui.ctx().clone());
            }
            if self.theme == ThemeMode::System {
                setting_hint(ui, s.theme_system_hint, pal);
            }

            setting_label(ui, s.ui_scale_label, pal);
            let new_scale = enum_combo(
                ui,
                "ui_scale",
                self.settings.ui_scale,
                &UiScale::all(),
                |sc| sc.label(lang),
            );
            if let Some(sc) = new_scale {
                self.set_ui_scale(sc, ui.ctx().clone());
            }

            ui.add_space(10.0);
            let mut reduce = self.settings.reduce_motion;
            if checkbox(ui, &mut reduce, s.reduce_motion, pal).changed() {
                self.set_reduce_motion(reduce, ui.ctx().clone());
            }
            setting_hint(ui, s.reduce_motion_hint, pal);
        });
    }
}

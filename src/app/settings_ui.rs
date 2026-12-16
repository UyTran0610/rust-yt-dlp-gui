use super::*;

impl App {
    // ------------------------------------------------------------------
    // Panel Cài đặt
    // ------------------------------------------------------------------

    /// Một mục công cụ trong panel Cài đặt: trạng thái, đường dẫn và nút
    /// "Kiểm tra cập nhật" — nút cập nhật chỉ hiện khi thật sự có bản mới.
    fn tool_section(&mut self, ui: &mut egui::Ui, tool: Tool, pal: &Palette) {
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

        ui.label(RichText::new(name).bold_font().color(pal.fg));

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
                match &version {
                    Some(v) => format!("Đã cài, phiên bản {v}"),
                    None => "Đã cài".to_string(),
                },
                pal.success,
            ),
            ToolStatus::Working(done, total) => (
                if *total > 0 {
                    format!(
                        "Đang tải {name}… {} / {}",
                        format_bytes(*done as f64),
                        format_bytes(*total as f64)
                    )
                } else {
                    format!("Đang tải {name}…")
                },
                pal.accent,
            ),
            ToolStatus::Missing if node_only => (
                "Chưa tìm thấy Node.js. Cài từ nodejs.org hoặc chọn Tự động".to_string(),
                pal.error,
            ),
            ToolStatus::Missing => (tool.missing_hint().to_string(), pal.error),
            ToolStatus::Failed(e) => (format!("Lỗi: {e}"), pal.error),
            ToolStatus::Unknown => ("Đang kiểm tra…".to_string(), pal.muted),
        };
        ui.horizontal(|ui| {
            if matches!(status, ToolStatus::Unknown) {
                spinner(ui);
            }
            ui.label(RichText::new(text).color(color).size(SIZE_SECONDARY));
        });
        if let Some(p) = &path {
            path_line(ui, p, pal);
        }

        let mut install = false;
        let mut check = false;
        let mut probe_custom = false;
        match &status {
            ToolStatus::Unknown => {}
            ToolStatus::Missing if node_only => {}
            ToolStatus::Ready if other_runtime => {}
            ToolStatus::Working(done, total) => {
                let pct = if *total > 0 {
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
            ToolStatus::Missing | ToolStatus::Failed(_) => {
                if custom_path {
                    ui.label(
                        RichText::new(if custom_missing {
                            "Không tìm thấy file ở đường dẫn riêng. Sửa hoặc xoá đường dẫn đó để app tự tải"
                        } else {
                            "Đang dùng đường dẫn riêng. Sửa hoặc xoá đường dẫn đó để app tự tải"
                        })
                        .color(pal.muted)
                        .size(SIZE_SECONDARY),
                    );
                    if ui
                        .add(secondary_button("Kiểm tra đường dẫn", pal))
                        .clicked()
                    {
                        probe_custom = true;
                    }
                } else {
                    let label = if matches!(status, ToolStatus::Failed(_)) {
                        "Thử tải lại".to_string()
                    } else if tool == Tool::Js {
                        "Tải Deno".to_string()
                    } else {
                        format!("Tải {name}")
                    };
                    if ui.add(primary_button(&label, pal)).clicked() {
                        install = true;
                    }
                }
            }
            ToolStatus::Ready if custom_path => {
                ui.label(
                    RichText::new(if custom_missing {
                        "Không tìm thấy file ở đường dẫn riêng; đang dùng bản tự tìm"
                    } else {
                        "Đang dùng đường dẫn riêng. Hãy tự cập nhật file đó"
                    })
                    .color(pal.muted)
                    .size(SIZE_SECONDARY),
                );
            }
            ToolStatus::Ready => {
                ui.horizontal(|ui| match &update {
                    UpdateCheck::Checking => {
                        ui.add_enabled(false, secondary_button("Đang kiểm tra…", pal));
                        spinner(ui);
                    }
                    UpdateCheck::Available(v) => {
                        if ui.add(primary_button(&format!("Cập nhật lên {v}"), pal)).clicked() {
                            install = true;
                        }
                    }
                    _ => {
                        if ui.add(secondary_button("Kiểm tra cập nhật", pal)).clicked() {
                            check = true;
                        }
                    }
                });
                match &update {
                    UpdateCheck::UpToDate => {
                        ui.label(
                            RichText::new("✓ Đang dùng bản mới nhất")
                                .color(pal.success)
                                .size(SIZE_SECONDARY),
                        );
                    }
                    UpdateCheck::Available(_) => {
                        ui.label(
                            RichText::new("Có bản mới. Bấm để cập nhật")
                                .color(pal.accent)
                                .size(SIZE_SECONDARY),
                        );
                    }
                    UpdateCheck::Failed(e) => {
                        ui.label(
                            RichText::new(format!("Không kiểm tra được: {e}"))
                                .color(pal.error)
                                .size(SIZE_SECONDARY),
                        );
                    }
                    UpdateCheck::Idle | UpdateCheck::Checking => {}
                }
            }
        }

        if install {
            match tool {
                Tool::Ytdlp => self.update_ytdlp(),
                Tool::Ffmpeg => self.install_ffmpeg(),
                Tool::Js => self.install_js_runtime(),
            }
        }
        if check {
            self.check_update(tool);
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
            ui.label(RichText::new("Cài đặt").size(16.0).bold_font().color(pal.fg));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if close_button(ui, 26.0, &pal).on_hover_text("Đóng (Esc)").clicked() {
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
                ui.collapsing("Thông tin kỹ thuật", |ui| {
                    ui.label(
                        RichText::new(format!("Cài đặt: {}", paths::settings_file().display()))
                            .color(pal.muted)
                            .size(SIZE_SECONDARY),
                    );
                    ui.label(
                        RichText::new(format!("Công cụ: {}", paths::tools_dir().display()))
                            .color(pal.muted)
                            .size(SIZE_SECONDARY),
                    );
                    ui.label(
                        RichText::new(format!("Phiên bản: {}", env!("CARGO_PKG_VERSION")))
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
        settings_section(ui, "Nơi lưu & định dạng", pal.fg, true, None, |ui| {
            setting_label(ui, "Lưu file vào", pal);
            path_line(ui, &self.output_dir, pal);
            ui.horizontal(|ui| {
                if ui.button("Chọn thư mục…").clicked() {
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
                if ui.button("Mở thư mục").clicked() {
                    paths::open_dir(&self.output_dir);
                }
            });

            setting_label(ui, "Mẫu đặt tên file", pal);
            // Để trống = dùng mẫu mặc định. Trước đây ô luôn điền sẵn mẫu mặc
            // định nên không phân biệt được với giá trị người dùng nhập.
            let mut template = self.settings.filename_template.clone().unwrap_or_default();
            if template.trim() == crate::download::DEFAULT_FILENAME_TEMPLATE {
                template.clear();
            }
            let resp = ui.add(
                egui::TextEdit::singleline(&mut template)
                    .desired_width(f32::INFINITY)
                    .hint_text(example_hint(crate::download::DEFAULT_FILENAME_TEMPLATE, pal)),
            );
            if resp.changed() {
                self.settings.filename_template = Some(template);
            }
            // Ngoài khối `changed()`: changed và lost_focus không bao giờ
            // cùng đúng một frame. Chỉ ghi đĩa khi rời ô nhập.
            d.changed |= resp.lost_focus();
            setting_hint(
                ui,
                "Để trống dùng mẫu mặc định. Có thể dùng %(title)s, %(uploader)s, %(id)s; \
                 nên giữ .%(ext)s ở cuối.",
                pal,
            );

            setting_label(ui, "Ưu tiên khi tải video (MP4)", pal);
            let new_codec = enum_combo(
                ui,
                "video_codec",
                self.settings.video_codec,
                &VideoCodec::all(),
                |c| c.label(),
            );
            if let Some(c) = new_codec {
                self.settings.video_codec = c;
                d.changed = true;
                d.codec_changed = true;
            }
            setting_hint(
                ui,
                "Chọn \"Ưu tiên tương thích\" nếu video không mở được trên TV hoặc điện thoại cũ. \
                 Đổi lại, YouTube thường chỉ có H.264 tới 1080p.",
                pal,
            );

            setting_label(ui, "Định dạng âm thanh", pal);
            let new_audio = enum_combo(
                ui,
                "audio_format",
                self.settings.audio_format,
                &AudioFormat::all(),
                |f| f.label(),
            );
            if let Some(f) = new_audio {
                self.settings.audio_format = f;
                d.changed = true;
            }
            setting_hint(
                ui,
                "Dùng khi chọn nút âm thanh (bên cạnh MP4) ở màn hình chính.",
                pal,
            );
            // Chất lượng chỉ có ý nghĩa với MP3.
            if self.settings.audio_format == AudioFormat::Mp3 {
                setting_label(ui, "Chất lượng MP3", pal);
                let new_quality = enum_combo(
                    ui,
                    "mp3_quality",
                    self.settings.mp3_quality,
                    &Mp3Quality::all(),
                    |q| q.label(),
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
        settings_section(ui, "Playlist & livestream", pal.fg, false, None, |ui| {
            setting_label(ui, "Khi link là playlist hoặc kênh", pal);
            let new_playlist = enum_combo(
                ui,
                "playlist_mode",
                self.settings.playlist_mode,
                &PlaylistMode::all(),
                |m| m.label(),
            );
            if let Some(m) = new_playlist {
                self.settings.playlist_mode = m;
                d.changed = true;
            }
            setting_hint(
                ui,
                "Tự động: link video tải một video, link playlist/kênh tải cả danh sách.",
                pal,
            );

            ui.add_space(10.0);
            d.changed |= checkbox(
                ui,
                &mut self.settings.download_archive,
                "Bỏ qua video đã tải trước đây",
                pal,
            )
            .changed();
            setting_hint(
                ui,
                "Dùng để tải lại playlist/kênh mà chỉ lấy video mới. Bỏ mục khỏi danh sách \
                 \"Đã tải\" không xoá ghi nhớ này.",
                pal,
            );

            setting_label(ui, "Bộ lọc video", pal);
            d.changed |=
                opt_text_field(ui, &mut self.settings.match_filters, "!is_live", pal).lost_focus();
            setting_hint(
                ui,
                "Cú pháp yt-dlp: !is_live = bỏ qua livestream đang phát; duration > 60 = \
                 chỉ video dài hơn 1 phút. Để trống nếu không rõ.",
                pal,
            );

            setting_label(ui, "Livestream", pal);
            d.changed |= checkbox(
                ui,
                &mut self.settings.live_from_start,
                "Tải livestream từ đầu buổi phát",
                pal,
            )
            .changed();
            d.changed |= checkbox(
                ui,
                &mut self.settings.wait_for_video,
                "Chờ nếu livestream/premiere chưa bắt đầu",
                pal,
            )
            .changed();
            setting_hint(ui, "Tải từ đầu chỉ hỗ trợ một số trang như YouTube, Twitch.", pal);
        });
    }

    /// Nhóm 3 — Phụ đề và thông tin nhúng vào file. Tuỳ chọn phụ đề chi tiết
    /// chỉ hiện khi đã bật nhúng hoặc lưu phụ đề.
    fn settings_subtitles(&mut self, ui: &mut egui::Ui, pal: &Palette, d: &mut SettingsDelta) {
        settings_section(ui, "Phụ đề & thông tin file", pal.fg, false, None, |ui| {
            d.changed |= checkbox(
                ui,
                &mut self.settings.embed_subtitles,
                "Nhúng phụ đề vào video (cần ffmpeg)",
                pal,
            )
            .changed();
            d.changed |= checkbox(
                ui,
                &mut self.settings.subtitle_separate,
                "Lưu phụ đề thành file riêng",
                pal,
            )
            .changed();

            if self.settings.embed_subtitles || self.settings.subtitle_separate {
                d.changed |= checkbox(
                    ui,
                    &mut self.settings.subtitle_auto,
                    "Lấy cả phụ đề tự động của YouTube",
                    pal,
                )
                .changed();

                setting_label(ui, "Ngôn ngữ phụ đề", pal);
                d.changed |=
                    opt_text_field(ui, &mut self.settings.subtitle_langs, "vi,en.*", pal).lost_focus();
                setting_hint(ui, "Để trống sẽ lấy tiếng Việt và tiếng Anh.", pal);

                setting_label(ui, "Chuyển phụ đề sang định dạng", pal);
                d.changed |=
                    opt_text_field(ui, &mut self.settings.convert_subs, "srt", pal).lost_focus();
                setting_hint(ui, "Để trống = giữ định dạng gốc. Chuyển định dạng cần ffmpeg.", pal);
            }

            setting_label(ui, "Thông tin đi kèm", pal);
            d.changed |= checkbox(
                ui,
                &mut self.settings.embed_thumbnail,
                "Nhúng ảnh bìa vào file (cần ffmpeg)",
                pal,
            )
            .changed();
            d.changed |= checkbox(
                ui,
                &mut self.settings.embed_metadata,
                "Nhúng thông tin (tên, tác giả, album…) vào file (cần ffmpeg)",
                pal,
            )
            .changed();
        });
    }

    /// Nhóm 4 — Cắt đoạn: quảng cáo SponsorBlock, một đoạn thời gian, chapter.
    fn settings_cutting(&mut self, ui: &mut egui::Ui, pal: &Palette, d: &mut SettingsDelta) {
        settings_section(ui, "Cắt đoạn & chapter", pal.fg, false, None, |ui| {
            setting_label(ui, "Đoạn quảng cáo (SponsorBlock)", pal);
            let new_sb = enum_combo(
                ui,
                "sponsorblock",
                self.settings.sponsorblock,
                &SponsorBlockMode::all(),
                |m| m.label(),
            );
            if let Some(m) = new_sb {
                self.settings.sponsorblock = m;
                d.changed = true;
            }
            setting_hint(
                ui,
                "Chỉ áp dụng cho YouTube, theo dữ liệu do cộng đồng đóng góp. Cần ffmpeg.",
                pal,
            );

            if self.settings.sponsorblock != SponsorBlockMode::Off {
                setting_label(ui, "Loại đoạn cần xử lý", pal);
                d.changed |= opt_text_field(
                    ui,
                    &mut self.settings.sponsorblock_categories,
                    "sponsor,intro,outro",
                    pal,
                )
                .lost_focus();
                setting_hint(
                    ui,
                    "Cách nhau bằng dấu phẩy. Để trống = chỉ đoạn tài trợ (sponsor).",
                    pal,
                );
            }

            setting_label(ui, "Chỉ tải một đoạn", pal);
            d.changed |=
                opt_text_field(ui, &mut self.settings.download_sections, "*01:20-03:45", pal)
                    .lost_focus();
            setting_hint(
                ui,
                "Dấu * ở đầu nghĩa là khoảng thời gian. Áp dụng cho mọi video tải sau đó \
                 nên nhớ xoá khi xong. Để trống = tải cả video. Cần ffmpeg.",
                pal,
            );

            setting_label(ui, "Chapter", pal);
            d.changed |= checkbox(
                ui,
                &mut self.settings.embed_chapters,
                "Giữ các mốc chapter trong file (cần ffmpeg)",
                pal,
            )
            .changed();
            d.changed |= checkbox(
                ui,
                &mut self.settings.split_chapters,
                "Tách thành nhiều file theo chapter (cần ffmpeg)",
                pal,
            )
            .changed();
        });
    }

    /// Nhóm 5 — Mạng và đăng nhập: cookie, proxy, tốc độ, số luồng.
    fn settings_network(&mut self, ui: &mut egui::Ui, pal: &Palette, d: &mut SettingsDelta) {
        settings_section(ui, "Mạng & đăng nhập", pal.fg, false, None, |ui| {
            setting_label(ui, "Cookie đăng nhập từ trình duyệt", pal);
            let new_cookie = enum_combo(
                ui,
                "cookie_source",
                self.settings.cookie_source,
                &CookieSource::all(),
                |c| c.label(),
            );
            if let Some(c) = new_cookie {
                self.settings.cookie_source = c;
                d.changed = true;
            }
            setting_hint(
                ui,
                "Dùng cho video cần đăng nhập. Chọn trình duyệt bạn đang đăng nhập.",
                pal,
            );

            setting_label(ui, "Hoặc dùng file cookies.txt", pal);
            let edit = path_field(
                ui,
                &mut self.settings.cookies_file,
                "cookies_file",
                r"C:\Users\ten\cookies.txt",
                "cookies.txt",
                &["txt"],
                pal,
                &self.dialogs,
                &self.rt,
                &self.egui_ctx,
            );
            d.changed |= edit.committed;
            setting_hint(
                ui,
                "Nếu Chrome/Edge báo khoá cookie, hãy dùng file này. Có file thì app dùng file, \
                 bỏ qua trình duyệt.",
                pal,
            );

            setting_label(ui, "Proxy", pal);
            d.changed |=
                opt_text_field(ui, &mut self.settings.proxy, "socks5://127.0.0.1:1080", pal)
                    .lost_focus();
            setting_hint(
                ui,
                "Chỉ điền khi mạng cần proxy. Để trống nếu không rõ. Mật khẩu trong \
                 proxy được lưu dạng văn bản thường trong settings.json — đừng chia sẻ \
                 thư mục này.",
                pal,
            );

            setting_label(ui, "Giới hạn tốc độ", pal);
            d.changed |=
                opt_text_field(ui, &mut self.settings.rate_limit, "2M", pal).lost_focus();
            setting_hint(
                ui,
                "Ví dụ 2M = 2 MB/giây, 500K = 500 KB/giây. Chỉ điền số thì hiểu là MB/giây. \
                 Để trống = không giới hạn.",
                pal,
            );

            setting_label(ui, "Số mảnh tải cùng lúc (mỗi video)", pal);
            // 0 (mặc định) đã là 1 mảnh nên không liệt kê thêm lựa chọn "1".
            const FRAGMENT_OPTIONS: [u32; 4] = [0, 2, 4, 8];
            let fragment_label = |n: u32| {
                if n == 0 {
                    "Mặc định (1 mảnh)".to_string()
                } else {
                    format!("{n} mảnh")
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
            setting_hint(
                ui,
                "Tăng tốc video chia mảnh, không phải số video tải cùng lúc. \
                 Để Mặc định nếu mạng yếu.",
                pal,
            );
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
        let (tools_missing, ffmpeg_missing) = self
            .tools
            .lock()
            .map(|t| {
                (
                    matches!(&t.ytdlp_status, ToolStatus::Missing | ToolStatus::Failed(_))
                        || matches!(&t.ffmpeg_status, ToolStatus::Missing | ToolStatus::Failed(_)),
                    t.ffmpeg_path.is_none(),
                )
            })
            .unwrap_or((false, false));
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

        settings_section(ui, "Công cụ & cập nhật", title_color, false, force_open, |ui| {
            ui.label(
                RichText::new(
                    "yt-dlp tải video, ffmpeg ghép hình và chuyển âm thanh, \
                     runtime giúp YouTube tải đủ định dạng.",
                )
                .color(pal.muted)
                .size(SIZE_SECONDARY),
            );

            ui.add_space(8.0);
            self.tool_section(ui, Tool::Ytdlp, pal);
            // Chỉ hiện nguồn khi đã có yt-dlp.
            if let Some(source) = self.tools.lock().ok().and_then(|t| t.ytdlp_path.clone()) {
                ui.label(
                    RichText::new(format!(
                        "Nguồn: {} · cập nhật từ {}",
                        ytdlp::source_label(&source),
                        ytdlp::repo_label(self.settings.update_channel)
                    ))
                    .color(pal.muted)
                    .size(SIZE_SECONDARY),
                );
            }

            setting_label(ui, "Kênh cập nhật yt-dlp", pal);
            let new_channel = enum_combo(
                ui,
                "update_channel",
                self.settings.update_channel,
                &UpdateChannel::all(),
                |c| c.label(),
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
            setting_hint(
                ui,
                "Chỉ đổi khi tải YouTube bị lỗi. Bản Thử nghiệm cập nhật hằng ngày.",
                pal,
            );

            setting_label(ui, "Đường dẫn yt-dlp riêng", pal);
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
            );
            self.track_tool_path(edit, d);
            setting_hint(ui, "Để trống = tự tìm.", pal);

            ui.add_space(12.0);
            ui.separator();
            ui.add_space(8.0);

            self.tool_section(ui, Tool::Ffmpeg, pal);
            if ffmpeg_missing {
                setting_hint(
                    ui,
                    format!(
                        "Bản cho Windows khoảng {} MB. Cần để ghép video và chuyển âm thanh.",
                        ffmpeg::WINDOWS_BUILD_SIZE_MB
                    ),
                    pal,
                );
            }
            setting_label(ui, "Đường dẫn ffmpeg riêng", pal);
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
            );
            self.track_tool_path(edit, d);
            setting_hint(ui, "Để trống = tự tìm.", pal);

            ui.add_space(12.0);
            ui.separator();
            ui.add_space(8.0);

            // `tool_section` đã có tiêu đề; khi tắt runtime thì tự vẽ tiêu đề.
            if self.settings.js_runtime == JsRuntimeChoice::None {
                ui.label(RichText::new(Tool::Js.name()).bold_font().color(pal.fg));
            } else {
                self.tool_section(ui, Tool::Js, pal);
            }
            setting_label(ui, "Runtime sử dụng", pal);
            let new_js = enum_combo(
                ui,
                "js_runtime",
                self.settings.js_runtime,
                &JsRuntimeChoice::all(),
                |c| c.label(),
            );
            if let Some(c) = new_js {
                self.settings.js_runtime = c;
                d.changed = true;
            }
            if self.settings.js_runtime == JsRuntimeChoice::None {
                setting_hint(
                    ui,
                    "Đã tắt. Video YouTube có thể thiếu định dạng chất lượng cao.",
                    pal,
                );
            } else {
                setting_hint(
                    ui,
                    "Giúp tải video YouTube chất lượng cao. Cứ để Tự động.",
                    pal,
                );
            }
        });
    }

    /// Nhóm 7 — Giao diện: chế độ sáng/tối, cỡ chữ, hiệu ứng.
    fn settings_appearance(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        settings_section(ui, "Giao diện", pal.fg, false, None, |ui| {
            setting_label(ui, "Chế độ sáng / tối", pal);
            let new_theme = enum_combo(ui, "theme", self.theme, &ThemeMode::all(), |t| t.label());
            if let Some(t) = new_theme {
                self.set_theme(t, ui.ctx().clone());
            }
            if self.theme == ThemeMode::System {
                setting_hint(ui, "Tự đổi sáng/tối theo cài đặt của Windows.", pal);
            }

            setting_label(ui, "Cỡ chữ và nút", pal);
            let new_scale = enum_combo(
                ui,
                "ui_scale",
                self.settings.ui_scale,
                &UiScale::all(),
                |s| s.label(),
            );
            if let Some(sc) = new_scale {
                self.set_ui_scale(sc, ui.ctx().clone());
            }

            ui.add_space(10.0);
            let mut reduce = self.settings.reduce_motion;
            if checkbox(ui, &mut reduce, "Giảm hiệu ứng chuyển động", pal).changed() {
                self.set_reduce_motion(reduce, ui.ctx().clone());
            }
            setting_hint(
                ui,
                "Tắt hiệu ứng trượt, mờ dần và vòng xoay chờ. Giao diện đổi ngay lập tức.",
                pal,
            );
        });
    }
}

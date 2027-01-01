//! `ytdlp-check` — công cụ dòng lệnh kiểm tra phần lõi (yt-dlp, ffmpeg, metadata).
//!
//! ```text
//! ytdlp-check.exe               # kiểm tra yt-dlp + ffmpeg (tự tải yt-dlp nếu thiếu)
//! ytdlp-check.exe <url>         # kiểm tra thêm việc đọc metadata của video
//! ytdlp-check.exe --download <url>   # kiểm tra cả việc tải thật
//! ```

const USAGE: &str = "Cách dùng: ytdlp-check [--download] [--install-ffmpeg] [--allow-custom-tools] [--template <mẫu>] [url]";

#[derive(Debug, Default, PartialEq, Eq)]
struct CliArgs {
    url: Option<String>,
    download: bool,
    install_ffmpeg: bool,
    allow_custom_tools: bool,
    template: Option<String>,
}

/// Phân tích tham số thuần để test được. URL đi qua cùng bộ chuẩn hoá với
/// GUI (`urls::parse_urls`) nên `www.…`, `ytsearch5:…`, magnet đều được nhận
/// — trước đây chỉ nhận chuỗi bắt đầu bằng "http" nên các dạng đó bị bỏ qua
/// mà vẫn báo OK. Tham số `--…` lạ là lỗi (thoát 2) thay vì bị bỏ qua âm thầm.
fn parse_args(args: &[String]) -> Result<CliArgs, String> {
    let mut out = CliArgs::default();
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        match arg.as_str() {
            "--download" => out.download = true,
            "--install-ffmpeg" => out.install_ffmpeg = true,
            "--allow-custom-tools" => out.allow_custom_tools = true,
            "--template" => {
                let value = args
                    .get(i + 1)
                    .ok_or_else(|| "--template cần một giá trị".to_string())?;
                if value.len() > 1 && value.starts_with('-') {
                    return Err("--template cần một giá trị".to_string());
                }
                out.template = Some(value.clone());
                i += 1;
            }
            _ if arg.len() > 1 && arg.starts_with('-') => {
                return Err(format!("tham số không nhận ra: {arg}"));
            }
            _ => {
                let parsed = rust_yt_dlp_gui::urls::parse_urls(arg);
                if parsed.len() != 1 {
                    return Err(format!("URL không hợp lệ: {arg}"));
                }
                if out.url.is_some() {
                    return Err(format!("chỉ nhận một URL, tham số thừa: {arg}"));
                }
                out.url = Some(parsed.into_iter().next().unwrap());
            }
        }
        i += 1;
    }
    Ok(out)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cli = match parse_args(&args) {
        Ok(cli) => cli,
        Err(e) => {
            eprintln!("{e}\n{USAGE}");
            std::process::exit(2);
        }
    };

    let rt = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("Không tạo được tokio runtime: {e}");
            std::process::exit(1);
        }
    };

    if let Err(e) = rt.block_on(rust_yt_dlp_gui::selftest::run(
        cli.url.as_deref(),
        cli.download,
        cli.install_ffmpeg,
        cli.allow_custom_tools,
        cli.template,
    )) {
        eprintln!("\nself test thất bại: {e:#}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn accepts_http_url() {
        let cli = parse_args(&args(&["https://example.com/watch?v=1"])).unwrap();
        assert_eq!(cli.url.as_deref(), Some("https://example.com/watch?v=1"));
    }

    #[test]
    fn accepts_www_and_search_and_magnet_like_gui() {
        let cli = parse_args(&args(&["www.youtube.com/watch?v=1"])).unwrap();
        assert_eq!(cli.url.as_deref(), Some("https://www.youtube.com/watch?v=1"));

        let cli = parse_args(&args(&["ytsearch5:bai hat"])).unwrap();
        assert_eq!(cli.url.as_deref(), Some("ytsearch5:bai hat"));

        let cli = parse_args(&args(&["magnet:?xt=urn:btih:abc"])).unwrap();
        assert_eq!(cli.url.as_deref(), Some("magnet:?xt=urn:btih:abc"));
    }

    #[test]
    fn template_value_is_not_taken_as_url() {
        let cli = parse_args(&args(&[
            "--download",
            "--template",
            "http://mau.local/%(title)s.%(ext)s",
            "https://example.com/v",
        ]))
        .unwrap();
        assert!(cli.download);
        assert_eq!(cli.template.as_deref(), Some("http://mau.local/%(title)s.%(ext)s"));
        assert_eq!(cli.url.as_deref(), Some("https://example.com/v"));
    }

    #[test]
    fn unknown_flag_and_missing_template_value_are_errors() {
        assert!(parse_args(&args(&["--downlaod"])).is_err());
        assert!(parse_args(&args(&["--template"])).is_err());
    }

    #[test]
    fn second_url_is_an_error_instead_of_silently_ignored() {
        assert!(parse_args(&args(&["https://a.example/x", "https://b.example/y"])).is_err());
    }

    #[test]
    fn junk_positional_is_an_error_not_silent_ok() {
        assert!(parse_args(&args(&["hello"])).is_err());
        assert!(parse_args(&args(&["youtube.com/watch?v=x"])).is_err());
        assert!(parse_args(&args(&["https://a.example/x https://b.example/y"])).is_err());
    }

    #[test]
    fn template_flag_as_value_is_an_error() {
        assert!(parse_args(&args(&["--template", "--download"])).is_err());
    }

    #[test]
    fn no_args_is_tools_only_check() {
        assert_eq!(parse_args(&args(&[])).unwrap(), CliArgs::default());
    }
}

//! Tải và cache thumbnail từ URL do nguồn bên ngoài cấp.
//!
//! URL thumbnail được tải tự động khi vẽ thẻ, nên module này giữ chính sách
//! an toàn mạng: chặn địa chỉ riêng/local (kể cả qua DNS và chuyển hướng),
//! nối đúng địa chỉ đã kiểm tra, giới hạn kích thước và số byte đọc.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, OnceLock};

/// Số ảnh thumbnail giữ trong bộ nhớ đệm (mỗi ảnh tối đa 5 MB).
pub(crate) const MAX_THUMB_CACHE_ENTRIES: usize = 500;
/// Trần dung lượng cho bộ đệm thumbnail: đếm theo byte, không chỉ số ảnh,
/// để 500 ảnh lớn không phình thành hàng GB RAM.
pub(crate) const MAX_THUMB_CACHE_BYTES: usize = 128 * 1024 * 1024;
/// URL thumbnail lỗi chỉ bị chặn thử lại trong khoảng này (mạng rớt thoáng qua không chặn vĩnh viễn).
pub(crate) const THUMB_FAILURE_COOLDOWN: std::time::Duration = std::time::Duration::from_secs(60);

/// Cache thumbnail kèm thứ tự dùng gần nhất: ảnh đang hiện được chạm tới
/// khi vẽ nên không bị trim đá ra trước ảnh ít dùng hơn.
#[derive(Default)]
pub(crate) struct ThumbCacheInner {
    map: HashMap<String, Arc<[u8]>>,
    /// Đầu hàng đợi là ảnh dùng ít gần nhất.
    order: VecDeque<String>,
}

impl ThumbCacheInner {
    pub(crate) fn len(&self) -> usize {
        self.map.len()
    }

    pub(crate) fn contains_key(&self, url: &str) -> bool {
        self.map.contains_key(url)
    }

    pub(crate) fn get_touch(&mut self, url: &str) -> Option<Arc<[u8]>> {
        let bytes = self.map.get(url)?.clone();
        if let Some(pos) = self.order.iter().position(|u| u == url) {
            self.order.remove(pos);
        }
        self.order.push_back(url.to_string());
        Some(bytes)
    }

    pub(crate) fn insert(&mut self, url: String, bytes: Arc<[u8]>) {
        if self.map.contains_key(&url) {
            if let Some(pos) = self.order.iter().position(|u| *u == url) {
                self.order.remove(pos);
            }
        }
        self.order.push_back(url.clone());
        self.map.insert(url, bytes);
    }

    pub(crate) fn remove(&mut self, url: &str) {
        self.order.retain(|u| u != url);
        self.map.remove(url);
    }
}

pub(crate) type ThumbCache = Arc<Mutex<ThumbCacheInner>>;

/// Giới hạn số ảnh trong bộ nhớ đệm thumbnail. Vượt quá thì bỏ bớt
/// ảnh dùng ít nhất trước (ảnh nào cũng tải lại được khi cần).
fn trim_thumb_cache(
    cache: &mut ThumbCacheInner,
    cap_entries: usize,
    cap_bytes: usize,
) -> Vec<String> {
    let mut total: usize = cache.map.values().map(|b| b.len()).sum();
    let mut evicted = Vec::new();
    while cache.len() > cap_entries || total > cap_bytes {
        let Some(key) = cache.order.pop_front() else {
            break;
        };
        if let Some(v) = cache.map.remove(&key) {
            total -= v.len();
            evicted.push(key);
        }
    }
    evicted
}

/// URL này tới lượt thử tải thumbnail lại chưa: chưa lỗi bao giờ hoặc đã
/// hết thời gian chờ. Mục hết chờ bị gỡ khỏi danh sách lỗi luôn.
pub(crate) fn thumb_retry_due(
    failed: &mut HashMap<String, std::time::Instant>,
    url: &str,
    now: std::time::Instant,
) -> bool {
    match failed.get(url) {
        None => true,
        Some(at) if now.duration_since(*at) < THUMB_FAILURE_COOLDOWN => false,
        Some(_) => {
            failed.remove(url);
            true
        }
    }
}

/// Địa chỉ IP thuộc mạng riêng/local — thumbnail từ nguồn ngoài không được
/// trỏ vào đây (LAN của người dùng) dù là IP literal hay tên tự phân giải.
fn ip_is_private(ip: &std::net::IpAddr) -> bool {
    use std::net::IpAddr;
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_multicast()
                || v4.is_broadcast()
                // Các dải `is_private` của std không phủ: "this host" 0/8,
                // CGNAT 100.64/10, 192.0.0/24, benchmark 198.18/15, reserved 240/4.
                || o[0] == 0
                || (o[0] == 100 && (64..=127).contains(&o[1]))
                || (o[0] == 192 && o[1] == 0 && o[2] == 0)
                || (o[0] == 198 && (o[1] == 18 || o[1] == 19))
                || o[0] >= 240
        }
        IpAddr::V6(v6) => {
            if v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || v6.is_unique_local()
                || v6.is_unicast_link_local()
            {
                return true;
            }
            // Địa chỉ mapped/compatible (::ffff:127.0.0.1) nối tới IPv4 thật
            // bên dưới OS — phải xét như IPv4, không xét như IPv6 riêng.
            if let Some(v4) = v6.to_ipv4() {
                return ip_is_private(&IpAddr::V4(v4));
            }
            let seg = v6.segments();
            // Địa chỉ chuyển đổi nhúng IPv4 bên dưới (NAT64 toàn cục/local,
            // 6to4, Teredo): host có bộ chuyển đổi có thể nối tới IPv4 đó.
            (seg[0] == 0x0064 && seg[1] == 0xff9b && seg[2] == 0 && seg[3] == 0 && seg[4] == 0 && seg[5] == 0)
                || (seg[0] == 0x0064 && seg[1] == 0xff9b && seg[2] == 1)
                || seg[0] == 0x2002
                || (seg[0] == 0x2001 && seg[1] == 0)
                // Site-local cũ fec0::/10 và dải documentation 2001:db8::/32 không route ra ngoài.
                || (seg[0] & 0xffc0) == 0xfec0 || (seg[0] == 0x2001 && seg[1] == 0x0db8)
        }
    }
}

/// Bỏ ngoặc của IPv6 literal (`[2606:…]` → `2606:…`) trước khi parse địa chỉ.
fn unbracket(host: &str) -> &str {
    host.strip_prefix('[')
        .and_then(|h| h.strip_suffix(']'))
        .unwrap_or(host)
}

/// Host của URL thumbnail có được phép tải không: chặn IP riêng/local dạng
/// literal và các tên local (`localhost`, `*.local`). Tên miền công khai
/// còn phải qua kiểm tra DNS ở `thumbnail_url_allowed`.
pub(crate) fn thumbnail_host_allowed(host: &str) -> bool {
    let lower = host.trim_end_matches('.').to_ascii_lowercase();
    let bare = unbracket(&lower);
    if bare.is_empty() {
        return false;
    }
    if let Ok(ip) = bare.parse::<std::net::IpAddr>() {
        return !ip_is_private(&ip);
    }
    !(bare == "localhost" || bare.ends_with(".localhost") || bare.ends_with(".local"))
}

/// URL thumbnail có được tải không: chỉ http/https, host không thuộc mạng
/// riêng/local, và mọi địa chỉ DNS của host đều là địa chỉ công khai.
/// Trả về các địa chỉ đã kiểm tra để nơi gọi nối đúng chúng (chống DNS
/// rebinding: phân giải lại lúc nối có thể ra địa chỉ riêng khác).
pub(crate) async fn thumbnail_url_allowed(url: &str) -> Option<Vec<std::net::SocketAddr>> {
    let parsed = reqwest::Url::parse(url).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    let host = parsed.host_str()?;
    if !thumbnail_host_allowed(host) {
        return None;
    }
    let port = parsed.port_or_known_default().unwrap_or(443);
    if let Ok(ip) = unbracket(host).parse::<std::net::IpAddr>() {
        return Some(vec![std::net::SocketAddr::new(ip, port)]);
    }
    let addrs: Vec<std::net::SocketAddr> = tokio::net::lookup_host((host, port)).await.ok()?.collect();
    if addrs.is_empty() || addrs.iter().any(|a| ip_is_private(&a.ip())) {
        return None;
    }
    Some(addrs)
}

/// Client nối đúng các địa chỉ đã kiểm tra cho host này: reqwest không
/// phân giải lại tên nên DNS đổi đáp án giữa kiểm tra và nối không lọt được.
fn pinned_client(host: &str, addrs: &[std::net::SocketAddr]) -> Option<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("rust-yt-dlp-gui/", env!("CARGO_PKG_VERSION")))
        .resolve_to_addrs(host, addrs)
        .build()
        .ok()
}

/// Dùng lại client đã ghim theo host kèm connection pool của nó: dựng
/// Client mới mỗi thumbnail bỏ pool (500 thumbnail cùng CDN là 500 lượt
/// bắt tay TLS). Chỉ dùng lại khi tập địa chỉ vừa phân giải lại khớp
/// đúng tập đã ghim lúc dựng — DNS đổi đáp án là dựng client mới.
type PinnedClientCache =
    Mutex<HashMap<String, (Vec<std::net::SocketAddr>, reqwest::Client)>>;

fn pinned_client_cache() -> &'static PinnedClientCache {
    static CACHE: OnceLock<PinnedClientCache> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn pinned_client_cached(
    host: &str,
    addrs: &[std::net::SocketAddr],
) -> Option<reqwest::Client> {
    let cache = pinned_client_cache();
    let mut sorted = addrs.to_vec();
    sorted.sort();
    if let Ok(guard) = cache.lock() {
        if let Some((cached_addrs, client)) = guard.get(host) {
            if *cached_addrs == sorted {
                return Some(client.clone());
            }
        }
    }
    let client = pinned_client(host, addrs)?;
    if let Ok(mut guard) = cache.lock() {
        if guard.len() > 64 {
            guard.clear();
        }
        guard.insert(host.to_string(), (sorted, client.clone()));
    }
    Some(client)
}

/// Đích chuyển hướng của một bước tải thumbnail: nối `Location` (kể cả
/// tương đối) vào URL hiện tại rồi áp chính sách allow/deny (chỉ http/https,
/// host không thuộc mạng riêng/local). Kiểm tra DNS vẫn chạy ở đầu mỗi vòng
/// lặp trong `cache_thumbnail`; hàm thuần này là chốt chặn để một đợt
/// refactor không vô tình nối thẳng tới đích chưa xét.
fn redirect_target_allowed(current: &str, location: &str) -> Option<String> {
    let next = reqwest::Url::parse(current).ok()?.join(location).ok()?;
    if !matches!(next.scheme(), "http" | "https") {
        return None;
    }
    if !thumbnail_host_allowed(next.host_str()?) {
        return None;
    }
    Some(next.to_string())
}

/// Thu nhỏ thumbnail về bề rộng hiển thị (gấp đôi 120px cho màn DPI cao) trước khi cache:
/// bản đã giải mã trong egui giữ nguyên kích thước ảnh gốc, ảnh 1280px tốn RAM gấp ~28 lần ảnh 240px.
fn downscale_thumb_bytes(bytes: &[u8]) -> Vec<u8> {
    // Đọc kích thước từ header trước: ảnh khai báo quá lớn (bom giải nén) bị
    // loại ngay, không đưa xuống bộ giải mã rồi vào egui decode lần nữa.
    // Trả Vec rỗng làm dấu hiệu loại; nơi gọi không cache gì cả.
    let dims = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()
        .and_then(|r| r.into_dimensions().ok());
    if let Some((w, h)) = dims {
        if w > 2000 || h > 2000 {
            return Vec::new();
        }
    }
    let mut reader = match image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
    {
        Ok(r) => r,
        // Giải mã hỏng thì loại luôn: trả bản gốc xuống egui sẽ giải mã
        // lại không qua các trần trên (loader dùng cùng crate image).
        Err(_) => return Vec::new(),
    };
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(2000);
    limits.max_image_height = Some(2000);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let Ok(img) = reader.decode() else {
        return Vec::new();
    };
    if img.width() <= 240 {
        return bytes.to_vec();
    }
    let small = img.thumbnail(240, 160);
    let mut out = Vec::new();
    match small.write_to(
        &mut std::io::Cursor::new(&mut out),
        image::ImageFormat::Jpeg,
    ) {
        Ok(()) => out,
        Err(_) => bytes.to_vec(),
    }
}

/// Tải + cache một thumbnail. Trả `false` khi tải/giải mã hỏng để nơi gọi đánh dấu không thử lại.
/// URL do nguồn bên ngoài cấp: đọc theo chunk và bỏ nếu quá 5 MB,
/// không nạp toàn bộ thân trả lời vào RAM.
pub(crate) async fn cache_thumbnail(
    client: &reqwest::Client,
    thumbs: &ThumbCache,
    url: String,
    ctx: Option<egui::Context>,
) -> bool {
    const MAX_THUMB_BYTES: usize = 5_000_000;
    if url.is_empty() {
        return false;
    }
    // Đã có trong cache thì không tải lại (fetch lại cùng URL, mục Đã tải đã preload...).
    if thumbs.lock().map(|t| t.contains_key(&url)).unwrap_or(false) {
        return true;
    }
    // URL thumbnail do trang ngoài cấp và được tải tự động khi vẽ thẻ:
    // không để nó trỏ vào mạng riêng/local của người dùng, kể cả qua
    // chuyển hướng — tự đi từng bước chuyển hướng và kiểm tra mỗi đích.
    let mut current_url = url.clone();
    let mut hops = 0usize;
    let mut resp = loop {
        let Some(addrs) = thumbnail_url_allowed(&current_url).await else {
            return false;
        };
        // IP literal đã kiểm tra ở trên thì nối thẳng; tên miền phải nối
        // đúng các địa chỉ vừa kiểm tra qua client ghim (xem `pinned_client`).
        let request_client = match reqwest::Url::parse(&current_url)
            .ok()
            .and_then(|u| u.host_str().map(str::to_string))
        {
            Some(host) if unbracket(&host).parse::<std::net::IpAddr>().is_ok() => client.clone(),
            Some(host) => match pinned_client_cached(&host, &addrs) {
                Some(c) => c,
                None => return false,
            },
            None => return false,
        };
        let r = match request_client.get(&current_url).send().await {
            Ok(r) => r,
            Err(_) => return false,
        };
        if !r.status().is_redirection() {
            break r;
        }
        // Quá 5 bước chuyển hướng thì bỏ qua như một URL hỏng.
        hops += 1;
        if hops > 5 {
            return false;
        }
        let Some(location) = r
            .headers()
            .get(reqwest::header::LOCATION)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string())
        else {
            return false;
        };
        let Some(next) = redirect_target_allowed(&current_url, &location) else {
            return false;
        };
        current_url = next;
    };
    if !resp.status().is_success() {
        return false;
    }
    let mut bytes: Vec<u8> = Vec::new();
    loop {
        match resp.chunk().await {
            Ok(Some(chunk)) => {
                if bytes.len() + chunk.len() > MAX_THUMB_BYTES {
                    return false;
                }
                bytes.extend_from_slice(&chunk);
            }
            Ok(None) => break,
            Err(_) => return false,
        }
    }
    let bytes = match tokio::task::spawn_blocking(move || downscale_thumb_bytes(&bytes)).await {
        Ok(v) => v,
        Err(_) => return false,
    };
    if bytes.is_empty() {
        return false;
    }
    let evicted = {
        let Ok(mut t) = thumbs.lock() else {
            return false;
        };
        t.insert(url, bytes.into());
        trim_thumb_cache(&mut t, MAX_THUMB_CACHE_ENTRIES, MAX_THUMB_CACHE_BYTES)
    };
    // Dọn cả bản đã giải mã tương ứng, nếu không decode cache của egui phình vô hạn.
    if let Some(ctx) = ctx {
        for key in &evicted {
            ctx.forget_image(&thumb_uri(key));
        }
        // Đánh thức frame để thẻ/row đang hiện placeholder vẽ ảnh vừa về.
        ctx.request_repaint();
    }
    true
}

/// URI dùng cho cả bytes cache lẫn decode cache của egui — phải thống nhất để `forget_image` đúng khoá.
pub(crate) fn thumb_uri(url: &str) -> String {
    format!("bytes://thumb_{}", stable_hash(url))
}

/// Hash ổn định để tạo khoá texture cho ảnh.
pub(crate) fn stable_hash(text: &str) -> u64 {
    let mut hash: u64 = 14695981039346656037;
    for byte in text.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(1099511628211);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumb_cache_trim_evicts_down_to_cap() {
        let mut cache = ThumbCacheInner::default();
        for i in 0..5 {
            cache.insert(format!("u{i}"), Arc::from(vec![1u8].into_boxed_slice()));
        }
        trim_thumb_cache(&mut cache, 2, usize::MAX);
        assert_eq!(cache.len(), 2);
        trim_thumb_cache(&mut cache, 10, usize::MAX);
        assert_eq!(cache.len(), 2);
        // Trần theo byte: thêm ảnh 10 byte, trần 15 byte → tổng không vượt 15.
        for i in 0..3 {
            cache.insert(
                format!("big{i}"),
                Arc::from(vec![1u8; 10].into_boxed_slice()),
            );
        }
        trim_thumb_cache(&mut cache, 10, 15);
        assert!(cache.map.values().map(|b| b.len()).sum::<usize>() <= 15);
    }

    #[test]
    fn downscale_rejects_oversized_dimensions() {
        use std::io::Cursor;
        // Ảnh đen đặc 2001x2000 nén PNG còn rất nhỏ nhưng giải mã tốn ~12 MB;
        // lớn hơn nữa (10000x10000) là bom RAM. Phải bị loại trước khi vào cache/egui decode.
        let img = image::DynamicImage::new_rgb8(2001, 2000);
        let mut png = Vec::new();
        img.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        assert!(downscale_thumb_bytes(&png).is_empty());
    }

    #[test]
    fn downscale_thumb_shrinks_wide_image_to_display_width() {
        use std::io::Cursor;
        let img = image::DynamicImage::new_rgb8(800, 400);
        let mut png = Vec::new();
        img.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let small = downscale_thumb_bytes(&png);
        let decoded = image::load_from_memory(&small).unwrap();
        assert_eq!(decoded.width(), 240);
        assert!(small.len() < png.len());
    }

    #[test]
    fn thumb_cache_evicts_least_recently_used() {
        let mut cache = ThumbCacheInner::default();
        for i in 0..5 {
            cache.insert(format!("u{i}"), Arc::from(vec![1u8].into_boxed_slice()));
        }
        // Ảnh đang hiện được chạm tới → không bị đá ra đầu tiên.
        assert!(cache.get_touch("u0").is_some());
        trim_thumb_cache(&mut cache, 2, usize::MAX);
        assert_eq!(cache.len(), 2);
        assert!(cache.contains_key("u0"));
        assert!(cache.contains_key("u4"));
        assert!(!cache.contains_key("u1"));
    }

    #[test]
    fn thumb_failure_retry_due_after_cooldown() {
        let mut failed: HashMap<String, std::time::Instant> = HashMap::new();
        let now = std::time::Instant::now();
        // Chưa từng lỗi → được thử.
        assert!(thumb_retry_due(&mut failed, "u", now));
        failed.insert("u".to_string(), now);
        // Mới lỗi → chưa thử lại.
        assert!(!thumb_retry_due(&mut failed, "u", now));
        // Hết thời gian chờ → được thử lại và được gỡ khỏi danh sách lỗi.
        let later = now + std::time::Duration::from_secs(61);
        assert!(thumb_retry_due(&mut failed, "u", later));
        assert!(!failed.contains_key("u"));
    }

    #[test]
    fn thumbnail_host_rejects_private_and_local_hosts() {
        for host in [
            "127.0.0.1",
            "192.168.1.1",
            "10.0.0.5",
            "172.16.0.1",
            "169.254.1.1",
            "0.0.0.0",
            "::1",
            "localhost",
            "foo.localhost",
            "printer.local",
            "",
            // IPv4-mapped IPv6 trỏ vào loopback/LAN: OS nối tới IPv4 thật.
            "::ffff:127.0.0.1",
            "::ffff:7f00:1",
            "::ffff:192.168.1.1",
            // Dải không phải địa chỉ public toàn cầu.
            "100.64.1.5",
            "0.1.2.3",
            "192.0.0.9",
            "198.18.0.5",
            "240.0.0.1",
            // IPv6 chuyển đổi nhúng IPv4 riêng: NAT64, 6to4, Teredo.
            "[64:ff9b::a00:1]",
            "[64:ff9b:1::a00:1]",
            "[2002:0a00:0001::1]",
            "[2001:0:4137:9e76::1]",
        ] {
            assert!(!thumbnail_host_allowed(host), "{host}");
        }
        assert!(thumbnail_host_allowed("8.8.8.8"));
        assert!(thumbnail_host_allowed("::ffff:8.8.8.8"));
        assert!(thumbnail_host_allowed("[2606:2800:220:1:248:1893:25c8:1946]"));
        assert!(thumbnail_host_allowed("172.32.0.1"));
        assert!(thumbnail_host_allowed("i.ytimg.com"));
    }

    #[tokio::test]
    async fn thumbnail_url_rejects_local_targets() {
        for url in [
            "http://127.0.0.1/x.jpg",
            "http://192.168.1.10/x.jpg",
            "http://localhost/x.jpg",
            "file:///etc/passwd",
            "http://[::ffff:127.0.0.1]/x.jpg",
        ] {
            assert!(thumbnail_url_allowed(url).await.is_none(), "{url}");
        }
        assert!(thumbnail_url_allowed("https://8.8.8.8/x.jpg").await.is_some());
        // IPv6 literal công khai phải parse được cả khi URL giữ ngoặc.
        assert!(
            thumbnail_url_allowed("http://[2606:2800:220:1:248:1893:25c8:1946]/x.jpg")
                .await
                .is_some()
        );
    }

    #[test]
    fn redirect_target_rejects_private_and_non_http_hops() {
        // Chuyển hướng tới mạng riêng/local hoặc scheme lạ phải bị chặn ngay
        // ở bước nối Location — không chờ vòng lặp sau mới xét.
        for (current, location) in [
            ("https://cdn.example.com/a.jpg", "file:///etc/passwd"),
            ("https://cdn.example.com/a.jpg", "http://127.0.0.1/x.jpg"),
            (
                "https://cdn.example.com/a.jpg",
                "http://169.254.169.254/latest/meta-data/",
            ),
            ("https://cdn.example.com/a.jpg", "//192.168.1.1/x.jpg"),
            ("https://cdn.example.com/a.jpg", "http://localhost/x.jpg"),
            ("https://cdn.example.com/a.jpg", "http://printer.local/x.jpg"),
        ] {
            assert!(
                redirect_target_allowed(current, location).is_none(),
                "{current} -> {location}"
            );
        }
        // Chuyển hướng tương đối nối vào URL hiện tại và được phép.
        assert_eq!(
            redirect_target_allowed("https://cdn.example.com/a/b.jpg", "/thumb.jpg").as_deref(),
            Some("https://cdn.example.com/thumb.jpg")
        );
        assert_eq!(
            redirect_target_allowed("https://cdn.example.com/a/b.jpg", "c.jpg").as_deref(),
            Some("https://cdn.example.com/a/c.jpg")
        );
        // Đích công khai tuyệt đối được phép (DNS của đích vẫn xét ở vòng lặp tải).
        assert_eq!(
            redirect_target_allowed("https://8.8.8.8/a.jpg", "https://i.ytimg.com/x.jpg")
                .as_deref(),
            Some("https://i.ytimg.com/x.jpg")
        );
    }
}

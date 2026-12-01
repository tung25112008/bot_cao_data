# 🚀 Tech News Scraper & Telegram Bot 24/7

> **Hệ thống cào, tổng hợp dữ liệu tin tức công nghệ đa nguồn và Telegram Bot daemon tự động 24/7 viết bằng Rust.**  
> Hỗ trợ đóng gói **Docker siêu nhẹ (~15MB)** và cấu hình **Deploy lên Render.com hoàn toàn MIỄN PHÍ 24/7**.

[![Rust](https://img.shields.io/badge/Rust-1.80%2B-orange.svg?logo=rust)](https://www.rust-lang.org/)
[![Tokio](https://img.shields.io/badge/Async-Tokio%201.38-blue.svg)](https://tokio.rs/)
[![Teloxide](https://img.shields.io/badge/Telegram-Teloxide%200.13-2CA5E0.svg?logo=telegram)](https://github.com/teloxide/teloxide)
[![SQLite](https://img.shields.io/badge/Database-SQLite%20Bundled-003B57.svg?logo=sqlite)](https://www.sqlite.org/)
[![Docker](https://img.shields.io/badge/Docker-15MB%20Multi--stage-2496ED.svg?logo=docker)](https://www.docker.com/)
[![Render](https://img.shields.io/badge/Deploy-Render.com%20Free-46E3B7.svg?logo=render)](https://render.com/)

---

## 📑 Mục lục
1. [Tính năng nổi bật](#-tính-năng-nổi-bật)
2. [Kiến trúc hệ thống](#-kiến-trúc-hệ-thống)
3. [Hướng dẫn tạo Bot Telegram & Lấy Token](#-hướng-dẫn-tạo-bot-telegram--lấy-token)
4. [Cấu hình biến môi trường (.env)](#-cấu-hình-biến-môi-trường-env)
5. [Cài đặt & Chạy cục bộ (Local)](#-cài-đặt--chạy-cục-bộ-local)
6. [Lưu dữ liệu lên Google Sheets (tuỳ chọn)](#-lưu-dữ-liệu-lên-google-sheets-tuỳ-chọn)
7. [Đóng gói Docker siêu nhẹ (~15MB)](#-đóng-gói-docker-siêu-nhẹ-15mb)
8. [Triển khai 24/7 lên Render.com (Miễn phí 100%)](#-triển-khai-247-lên-rendercom-miễn-phí-100)
9. [Danh sách lệnh Telegram Bot](#-danh-sách-lệnh-telegram-bot)
10. [Kiểm thử & Đảm bảo chất lượng (QA)](#-kiểm-thử--đảm-bảo-chất-lượng-qa)

---

## 🌟 Tính năng nổi bật

- ⚡ **Async Scraper đa nguồn hiệu năng cao**:
  - **Hacker News**: Tích hợp Firebase REST API v0, truy xuất danh mục Top / New / Best Stories, concurrency batch fetching với `join_all`.
  - **GitHub Trending**: Bóc tách HTML CSS selector theo ngôn ngữ lập trình & chu kỳ (daily / weekly / monthly), kèm cơ chế **Dual Fallback** tự động chuyển sang GitHub Search API nếu bị chặn.
  - **Tech News Feeds**: Hỗ trợ TechCrunch (RSS 2.0), Dev.to (RSS 2.0) và The Verge (Atom 1.0) qua parser lai `rss` & `quick-xml`, tự động chuẩn hóa ngày tháng (RFC 2822, RFC 3339) và làm sạch HTML tag.
- 🛡 **Chống trùng lặp dữ liệu (Deterministic Deduplication)**: Cơ chế băm SHA-256 kết hợp Source Code & URL, đảm bảo không lưu trùng lặp tin tức.
- 💾 **Lưu trữ SQLite & JSON**: Quản lý database quan hệ gọn nhẹ với SQLite transactions, hỗ trợ tìm kiếm toàn văn đa trường (search), truy vấn theo nguồn, phân trang và xuất nhập file JSON.
- 🤖 **Telegram Bot tương tác thông minh**:
  - Tích hợp framework `teloxide 0.13` với cơ chế command router.
  - Tự động fallback cào dữ liệu on-demand khi cơ sở dữ liệu chưa có sẵn tin tức.
  - Định dạng tin nhắn chuẩn HTML card với emoji, tags, badge nguồn, điểm đánh giá, số bình luận.
  - Tự động chia nhỏ tin nhắn chuẩn giới hạn **4096 ký tự** của Telegram API.
- 📢 **Broadcast Notification tự động 24/7**: Định kỳ quét tin mới, tự động phát hiện và gửi thông báo tin tức đến danh sách Subscribers và Channel ID quản trị.
- 🐳 **Docker Multi-Stage siêu gọn (~15MB)**: Build với Rust Musl Alpine, tối ưu dung lượng và bộ nhớ RAM (< 30MB khi chạy).

---

## 🏗 Kiến trúc hệ thống

```
┌────────────────────────────────────────────────────────────────────────┐
│                        CRAWLER MODULES (Rust)                          │
│   ┌──────────────────┐  ┌──────────────────┐  ┌──────────────────┐     │
│   │   Hacker News    │  │ GitHub Trending  │  │ Tech Feeds (RSS) │     │
│   │ (Firebase API v0)│  │(HTML / Search API│  │(TechCrunch/Devto/│     │
│   └────────┬─────────┘  └────────┬─────────┘  │    The Verge)    │     │
│            │                     │            └────────┬─────────┘     │
│            └─────────────────────┼─────────────────────┘               │
│                                  ▼                                     │
│                     ┌────────────────────────┐                         │
│                     │ CrawlerManager (async) │                         │
│                     │  • Concurrency join_all│                         │
│                     │  • Exponential Backoff │                         │
│                     │  • SHA-256 Hash Dedupl.│                         │
│                     └────────────┬───────────┘                         │
│                                  │                                     │
│                                  ▼                                     │
│                     ┌────────────────────────┐                         │
│                     │ SQLite Storage Engine  │                         │
│                     │ • news_items (Indexed) │                         │
│                     │ • subscribers (Alerts) │                         │
│                     └────────────┬───────────┘                         │
│                                  │                                     │
│            ┌─────────────────────┴─────────────────────┐               │
│            ▼                                           ▼               │
│  ┌───────────────────┐                       ┌───────────────────┐     │
│  │    CLI Runner     │                       │ Telegram Bot (24/7│     │
│  │ • crawl, list     │                       │ • Commands / Repl │     │
│  │ • search, stats   │                       │ • Auto Broadcast  │     │
│  │ • export, daemon  │                       │ • On-demand Crawl │     │
│  └───────────────────┘                       └───────────────────┘     │
└────────────────────────────────────────────────────────────────────────┘
```

### Cấu trúc thư mục mã nguồn
```
.
├── Cargo.toml                  # Khai báo crate dependencies & thông tin dự án
├── .env.example                # Mẫu cấu hình biến môi trường
├── Dockerfile                  # Docker multi-stage siêu nhẹ (~15MB)
├── .dockerignore               # Tối ưu hóa ngữ cảnh build Docker
├── docker-compose.yml          # Triển khai local / VPS nhanh chóng
├── render.yaml                 # Blueprint triển khai Render.com 24/7 (Free Web / Worker)
├── src/
│   ├── main.rs                 # CLI entrypoint, command router & 24/7 daemon loop
│   ├── lib.rs                  # Export modules thư viện dùng chung
│   ├── config.rs               # Quản lý cấu hình AppConfig từ file .env / ENV
│   ├── error.rs                # Hệ thống phân loại lỗi chuyên sâu với thiserror
│   ├── models/
│   │   ├── mod.rs              # Export models
│   │   └── item.rs             # Unified NewsItem schema & NewsSource enum
│   ├── crawler/
│   │   ├── mod.rs              # Scraper trait & CrawlerManager điều phối
│   │   ├── client.rs           # CrawlerHttpClient có retry, backoff, user-agent
│   │   ├── hackernews.rs       # Hacker News Firebase API Scraper
│   │   ├── github.rs           # GitHub Trending Scraper (HTML + Fallback Search API)
│   │   └── feeds.rs            # RSS 2.0 / Atom 1.0 Feeds Scraper (TechCrunch, Dev.to, The Verge)
│   ├── storage/
│   │   ├── mod.rs              # Storage trait
│   │   ├── sqlite.rs           # SqliteStorage implementation & schema
│   │   └── json.rs             # JSON exporter / importer
│   └── bot/
│       ├── mod.rs              # TelegramBotService & command handling
│       └── formatter.rs        # HTML card formatter & 4096-char chunker
└── tests/
    ├── crawler_test.rs         # Test suite cho các module cào tin tức
    ├── storage_and_bot_test.rs # Test suite cho SQLite, JSON & Telegram bot
    └── qa_verification_test.rs # Test suite kiểm thử ngoại lệ, bảo mật & edge cases
```

---

## 🤖 Hướng dẫn tạo Bot Telegram & Lấy Token

Để sử dụng tính năng bot và thông báo tự động, bạn chỉ mất **1 phút** để tạo bot trên Telegram:

### Bước 1: Tạo Bot qua @BotFather
1. Mở ứng dụng Telegram trên máy tính hoặc điện thoại.
2. Tìm kiếm người dùng **`@BotFather`** (chú ý có tích xanh chính chủ).
3. Gửi lệnh: `/start`
4. Gửi tiếp lệnh: `/newbot`
5. Nhập tên hiển thị cho Bot (ví dụ: `Tech News Aggregator`).
6. Nhập `username` cho bot (bắt buộc phải kết thúc bằng chữ `bot`, ví dụ: `my_tech_news_rust_bot`).
7. BotFather sẽ trả về chuỗi **HTTP API Access Token** có dạng:
   ```
   7123456789:AAHKyZq123456789ABCdefGhIJKlmNoPQRs
   ```
   👉 *Hãy sao chép chuỗi token này để gán vào `TELEGRAM_BOT_TOKEN`.*

### Bước 2: Thiết lập Menu Lệnh (Tùy chọn nhưng khuyên dùng)
Gửi lệnh `/setcommands` cho `@BotFather`, chọn bot vừa tạo, sau đó dán danh sách lệnh sau:
```
start - Khởi động bot và xem hướng dẫn
help - Hiển thị danh sách câu lệnh
latest - Lấy 10 tin tức công nghệ mới nhất
hn - Xem tin tức nổi bật từ Hacker News
github - Xem GitHub Trending repositories
news - Tin tức TechCrunch, Dev.to, The Verge
search - Tìm kiếm tin tức theo từ khóa
subscribe - Đăng ký nhận bản tin tự động 24/7
unsubscribe - Hủy đăng ký nhận tin
stats - Xem thống kê kho dữ liệu tin tức
```

### Bước 3: Lấy TELEGRAM_CHAT_ID (Nếu muốn nhận tin vào Channel / Group hoặc Chat riêng)
- **Nhận vào Chat riêng của bạn**:
  - Nhắn tin bất kỳ cho bot `@userinfobot` hoặc `@getmyid_bot` trên Telegram.
  - Bạn sẽ nhận được `Id` cá nhân của mình (ví dụ: `123456789`).
- **Nhận vào Channel / Group**:
  - Tạo Channel hoặc Group mới trên Telegram.
  - Thêm bot của bạn vào Channel/Group và **cấp quyền Quản trị viên (Admin)**.
  - Thêm bot `@getmyid_bot` vào Group hoặc forward 1 tin nhắn từ Channel sang `@getmyid_bot`.
  - Bạn sẽ nhận được Chat ID (thường bắt đầu bằng dấu trừ, ví dụ: `-1001234567890`).

---

## ⚙️ Cấu hình biến môi trường (.env)

Tạo file `.env` tại thư mục gốc dự án (sao chép từ `.env.example`):

```bash
cp .env.example .env
```

Nội dung chi tiết của file `.env`:

| Tên biến | Bắt buộc | Giá trị mặc định | Giải thích chi tiết |
| :--- | :---: | :---: | :--- |
| `TELEGRAM_BOT_TOKEN` | Khuyên dùng | *(trống)* | API Token nhận được từ `@BotFather`. Nếu để trống, tool vẫn cào tin qua CLI bình thường. |
| `TELEGRAM_CHAT_ID` | Tùy chọn | *(trống)* | Chat ID hoặc Channel ID để tự động phát sóng tin mới khi chạy daemon 24/7. |
| `DATABASE_PATH` | Không | `tech_news.db` | Đường dẫn file cơ sở dữ liệu SQLite (trên Docker thường đặt `/data/tech_news.db`). |
| `CRAWL_INTERVAL_SECS`| Không | `1800` | Chu kỳ cào tin tự động của daemon (tính bằng giây; 1800s = 30 phút). |
| `HTTP_TIMEOUT_SECS` | Không | `30` | Thời gian timeout tối đa cho mỗi HTTP request khi cào dữ liệu (giây). |
| `HTTP_USER_AGENT` | Không | *(Chrome 122)* | User-Agent gửi kèm trong HTTP headers khi gửi request đến các nguồn tin tức. |
| `RUST_LOG` | Không | `info` | Mức độ ghi log hệ thống (`trace`, `debug`, `info`, `warn`, `error`). |
| `PORT` | Tùy chọn | `10000` | Cổng HTTP Health Check tự động (khi deploy làm Free Web Service trên Render/PaaS). |
| `GOOGLE_SHEET_WEBHOOK_URL` | Tùy chọn | *(trống)* | URL Apps Script Web App để ghi tin mới lên Google Sheet. Để trống = tắt tính năng này. Xem [mục Google Sheets](#-lưu-dữ-liệu-lên-google-sheets-tuỳ-chọn). |
| `GOOGLE_SHEET_SECRET` | Tùy chọn | *(trống)* | Chuỗi bí mật dùng chung, phải khớp Script property `SHARED_SECRET` bên Apps Script. Nên đặt. |

---

## 💻 Cài đặt & Chạy cục bộ (Local)

### Yêu cầu hệ thống
- Đã cài đặt [Rust & Cargo](https://rustup.rs/) (phiên bản 1.75 trở lên).
- Hệ điều hành: Windows, macOS, hoặc Linux.

### 1. Cào tin tức một lần (Crawl)
```bash
# Cào tất cả các nguồn và hiển thị dạng danh sách CLI đẹp mắt
cargo run -- crawl

# Cào riêng Hacker News (15 tin) và lưu vào SQLite
cargo run -- crawl --source hn --limit 15 --save

# Cào GitHub Trending theo ngôn ngữ Rust và xuất ra file JSON
cargo run -- crawl --source github --language rust --export trending_rust.json

# Cào tin tức TechCrunch, Dev.to, The Verge và in ra stdout định dạng JSON
cargo run -- crawl --source techcrunch --json
```

### 2. Xem và Tìm kiếm tin trong Database SQLite
```bash
# Xem danh sách 10 tin tức mới nhất từ cơ sở dữ liệu
cargo run -- list --limit 10

# Lọc tin theo nguồn cụ thể
cargo run -- list --source github --limit 5

# Tìm kiếm tin tức theo từ khóa (tìm trong cả title, summary và ngôn ngữ)
cargo run -- search "tokio"
cargo run -- search "artificial intelligence"

# Xem thống kê tổng số tin tức và số lượng người đăng ký (Subscribers)
cargo run -- stats

# Xuất toàn bộ dữ liệu ra file JSON dự phòng
cargo run -- export --output backup_news.json
```

### 3. Chạy Daemon 24/7 kết hợp Telegram Bot
```bash
# Khởi chạy daemon chạy nền liên tục (vừa cào định kỳ, vừa lắng nghe lệnh Telegram Bot)
cargo run -- daemon

# Tùy chỉnh chu kỳ cào mỗi 10 phút (600 giây)
cargo run -- daemon --interval 600

# Chạy daemon thuần túy cào tin định kỳ (tắt Telegram Bot)
cargo run -- daemon --no-bot

# Chỉ chạy riêng Telegram Bot ở tiền cảnh (không lặp scheduler)
cargo run -- bot
```

---

## 📊 Lưu dữ liệu lên Google Sheets (tuỳ chọn)

Mặc định tool ghi vào SQLite. Nếu bạn bật thêm sink này, mọi tin **mới** cũng được
đẩy lên một Google Sheet để xem, lọc, chia sẻ hoặc dùng làm báo cáo.

Nó giải quyết 2 việc cùng lúc:

1. **Dữ liệu bền vững miễn phí.** Trên Render Free Tier không có persistent disk nên
   file SQLite bị xoá sau mỗi lần deploy. Google Sheet thì không.
2. **Chống gửi trùng Telegram.** Sheet đọc cột `ID` trước khi ghi, nên dòng đã có sẽ
   bị bỏ qua. Nhờ đó, sau khi redeploy (SQLite trắng), tool **không** bắn lại tin cũ.

### Cách hoạt động

```
daemon ──POST JSON──► Apps Script Web App ──► Google Sheet
                      (đọc cột A = ID, bỏ dòng đã tồn tại)
       ◄── {"ok":true,"appended":["hn_ab12…"],"skipped":7,"total":30} ──
```

Phía Rust **không** cần Google Cloud project, OAuth client, service-account JSON
hay Google Sheets API key. Toàn bộ quyền ghi nằm trong Apps Script gắn với chính
bảng tính của bạn — thứ duy nhất cần là URL Web App.

### Cài đặt (làm 1 lần, khoảng 2 phút)

**Bước 1.** Tạo một Google Sheet trống, đặt tên tuỳ ý (ví dụ `Tech News`).

**Bước 2.** Trong Sheet: **Extensions → Apps Script**.

**Bước 3.** Xoá toàn bộ code mẫu, dán nội dung file
[`scripts/GoogleSheetSink.gs`](scripts/GoogleSheetSink.gs) vào, bấm **Save** (Ctrl+S).

**Bước 4.** (Nên làm) **Project Settings → Script properties → Add property**:

| Property | Value |
| :--- | :--- |
| `SHARED_SECRET` | một chuỗi bí mật bất kỳ, ví dụ `technews-2026-x7Kq` |

**Bước 5.** **Deploy → New deployment → Select type: Web app**

| Trường | Giá trị |
| :--- | :--- |
| Description | `Tech News Sink` |
| Execute as | **Me** |
| Who has access | **Anyone** ← bắt buộc, nếu không Rust sẽ nhận về trang HTML đăng nhập |

Bấm **Deploy**, cấp quyền, rồi copy **Web app URL** (dạng
`https://script.google.com/macros/s/AKfy…/exec`).

**Bước 6.** Đặt biến môi trường cho tool:

```bash
GOOGLE_SHEET_WEBHOOK_URL=https://script.google.com/macros/s/AKfy…/exec
GOOGLE_SHEET_SECRET=technews-2026-x7Kq
```

> ⚠️ Mỗi lần sửa code trong Apps Script phải **Deploy → Manage deployments → Edit →
> Version: New version**, nếu không URL cũ vẫn chạy code cũ.

### Các cột trong Google Sheet

Tab mặc định tên `News`, header được tạo tự động ở lần ghi đầu tiên:

| Cột | Nội dung |
| :--- | :--- |
| `ID` | Khoá chống trùng (dùng nội bộ, đừng sửa) |
| `Title` | Tiêu đề bài / tên repo |
| `URL` | Link gốc |
| `Source` | Hacker News, GitHub Trending, TechCrunch, Dev.to, The Verge |
| `Author` | Tác giả / chủ repo |
| `Score` | Điểm HN / số star |
| `Comments` | Số bình luận |
| `Published At` | Thời điểm đăng (ISO 8601, UTC) |
| `Summary` | Mô tả ngắn |
| `Category` | Ngôn ngữ lập trình hoặc chuyên mục |
| `Scraped At` | Thời điểm tool cào được tin |

### Kiểm tra sink có hoạt động không

Mở thẳng **Web app URL** bằng trình duyệt, phải thấy JSON:

```json
{"ok":true,"message":"Tech News Scraper Google Sheet sink is alive","sheet":"News","rows":0}
```

Nếu thấy trang đăng nhập Google hoặc HTML → chưa đặt *Who has access: Anyone*.
Nếu thấy `{"ok":false,"error":"Invalid shared secret"}` → `GOOGLE_SHEET_SECRET` không khớp.

Trong Apps Script editor bạn cũng có thể chọn hàm `testAppend` → **Run** để ghi thử 1 dòng.

### Cách dùng từ tool

```bash
# Đẩy toàn bộ dữ liệu đang có trong SQLite lên Sheet (backfill / chạy lại khi cần)
tech-news-scraper sync-sheet --limit 1000

# Daemon: tự đẩy tin mới mỗi chu kỳ; Telegram chỉ báo cho dòng Sheet thật sự thêm mới
tech-news-scraper daemon

# Crawl một lần: mọi tin cào được đều được gửi lên, Sheet tự lọc dòng trùng
tech-news-scraper crawl --limit 20
```

Log tương ứng khi chạy:

```
📊 [Daemon] Đã đẩy 12 dòng mới lên Google Sheet (bỏ qua 18 dòng đã tồn tại).
📢 [Daemon] Đã gửi thông báo tin mới tới 1 chats.
```

Nếu Sheet lỗi (sai URL, mất mạng, hết quota), tool chỉ ghi `warn!` và **vẫn chạy
tiếp** bằng SQLite — sink không bao giờ làm chết daemon.

### Giới hạn cần biết

| Giới hạn | Thực tế |
| :--- | :--- |
| Apps Script: ~6 phút / lần chạy | Chu kỳ 30 phút → thừa sức |
| Apps Script: quota 90 phút thực thi/ngày (tài khoản cá nhân) | Mỗi lần ghi ~1 giây → không đáng kể |
| Google Sheet: 10 triệu ô | 11 cột → ~900.000 dòng, đủ dùng nhiều năm |
| Ghi đồng thời | Apps Script dùng `LockService` nên không bị trùng dòng |

Đây **không** phải cơ sở dữ liệu giao dịch: đừng dùng Sheet làm nơi ghi song song
tần suất cao. Muốn SQLite bền vững tại chỗ thì nâng Render lên gói Starter và thêm
`disk` mount tại `/data` (xem ghi chú trong [`render.yaml`](render.yaml)).

---

## 🐳 Đóng gói Docker siêu nhẹ (~15MB)

Dự án sử dụng kỹ thuật **Multi-stage build** với `rust:1-alpine` (musl static build) và base image `alpine:3.20`, loại bỏ toàn bộ symbol bảng và dependency thừa:
- Dung lượng binary sau khi `strip`: **~7MB**
- Dung lượng toàn bộ Docker Image cuối cùng: **~15MB**
- Mức tiêu hao RAM khi chạy: **~25MB - 35MB**

### 1. Build Docker Image
```bash
docker build -t tech-news-scraper:latest .
```

### 2. Chạy Container với Docker Run
Tạo thư mục `data` trên máy chủ để dữ liệu SQLite không bị mất khi restart container:
```bash
mkdir -p data

docker run -d \
  --name tech-news-scraper \
  --restart unless-stopped \
  -v $(pwd)/data:/data \
  -e TELEGRAM_BOT_TOKEN="your_bot_token_here" \
  -e TELEGRAM_CHAT_ID="your_chat_id_here" \
  -e CRAWL_INTERVAL_SECS=1800 \
  tech-news-scraper:latest
```

### 3. Chạy bằng Docker Compose (Khuyên dùng)
Chỉ cần cấu hình file `.env` và chạy:
```bash
docker compose up -d
```
Xem log container:
```bash
docker compose logs -f
```

---

## ☁️ Triển khai 24/7 lên Render.com (Miễn phí 100%)

Dự án cung cấp sẵn file cấu hình [render.yaml](./render.yaml) chuẩn Blueprint của Render.

### Cách 1: Triển khai Web Service Free 24/7 (100% Miễn phí)

Render cung cấp gói **Free Web Service** miễn phí (750 giờ/tháng).  
> **Điểm đặc biệt**: `tech-news-scraper` đã tích hợp sẵn **HTTP Health Check server siêu nhẹ** tự động kích hoạt khi có biến môi trường `PORT=10000`, giúp container vượt qua bài kiểm tra sức khỏe của Render một cách trơn tru!

#### Các bước thực hiện:
1. Đẩy mã nguồn dự án lên tài khoản **GitHub** hoặc **GitLab** cá nhân.
2. Truy cập [Render Dashboard](https://dashboard.render.com/) và đăng nhập (bằng GitHub).
3. Bấm **New +** -> Chọn **Web Service**.
4. Chọn repository `tech-news-scraper` của bạn.
5. Thiết lập thông số:
   - **Name**: `tech-news-scraper-free`
   - **Region**: `Singapore` (để kết nối nhanh nhất tới khu vực Châu Á)
   - **Environment**: `Docker`
   - **Dockerfile Path**: `./Dockerfile`
   - **Instance Type**: **Free** ($0/month)
6. Mục **Environment Variables** (Thêm các biến sau):
   - `TELEGRAM_BOT_TOKEN`: `token_lay_tu_botfather`
   - `TELEGRAM_CHAT_ID`: `chat_id_nhan_tin` (nếu có)
   - `DATABASE_PATH`: `/data/tech_news.db`
   - `CRAWL_INTERVAL_SECS`: `1800`
   - `PORT`: `10000`
7. Bấm **Create Web Service**. Render sẽ tự động build Docker và khởi chạy daemon 24/7.

> 💡 **Mẹo giữ Service không bao giờ ngủ (Keep-alive 24/7)**:  
> Web Service gói Free của Render có thể chuyển sang chế độ ngủ nếu không có HTTP traffic trong 15 phút. Bạn chỉ cần:
> 1. Đăng ký tài khoản miễn phí tại [UptimeRobot](https://uptimerobot.com/) hoặc [cron-job.org](https://cron-job.org/).
> 2. Tạo một HTTP Monitor trỏ đến URL của Render Web Service (ví dụ: `https://tech-news-scraper-free.onrender.com/`).
> 3. Đặt chu kỳ ping mỗi **10 phút** một lần. Service của bạn sẽ hoạt động 24/7 hoàn toàn miễn phí và không bao giờ bị tắt!

---

### Cách 2: Triển khai qua Render Blueprints (1 Cú Click)

1. Đẩy code lên GitHub.
2. Tại Render Dashboard, chọn **Blueprints** -> **New Blueprint Instance**.
3. Chọn repo `tech-news-scraper`. Render sẽ tự động đọc file [render.yaml](./render.yaml).
4. Nhập giá trị cho `TELEGRAM_BOT_TOKEN` và bấm **Apply**. Render sẽ tự động dựng toàn bộ dịch vụ.

---

## 📱 Danh sách lệnh Telegram Bot

| Lệnh | Ý nghĩa & Hành động |
| :--- | :--- |
| `/start` | Giới thiệu về Bot, hướng dẫn tính năng và các nút bấm lệnh nhanh. |
| `/help` | Hiển thị bảng tra cứu toàn bộ câu lệnh có sẵn. |
| `/latest` | Lấy 10 tin tức công nghệ mới nhất trong hệ thống (tự động cào on-demand nếu DB trống). |
| `/hn` | Xem danh sách bài viết & thảo luận hàng đầu từ **Hacker News**. |
| `/github` | Xem danh sách repositories đang thịnh hành trên **GitHub Trending**. |
| `/news` | Đọc tin bài công nghệ tổng hợp từ **TechCrunch**, **Dev.to** và **The Verge**. |
| `/search <từ khóa>` | Tìm kiếm nhanh tin tức (Ví dụ: `/search rust`, `/search gpt`, `/search kubernetes`). |
| `/subscribe` | Đăng ký nhận tin tức mới tự động ngay khi hệ thống 24/7 cào được bài mới. |
| `/unsubscribe` | Hủy đăng ký nhận thông báo tự động. |
| `/stats` | Hiển thị thống kê tổng số lượng bài viết theo nguồn và số người đăng ký. |

---

## 🧪 Kiểm thử & Đảm bảo chất lượng (QA)

Dự án sở hữu bộ test toàn diện đạt chuẩn chất lượng cao, bao quát mọi module:

```bash
# Chạy toàn bộ test suites
cargo test
```

### Các nhóm bài kiểm tra:
1. **Module Scraper & Network (`tests/crawler_test.rs`)**:
   - `test_multi_source_orchestration`: Kiểm tra tính đồng thời `join_all` giữa nhiều nguồn tin mà không làm nghẽn nhau.
   - `test_item_deduplication_hash`: Xác minh thuật toán băm SHA-256 chống lưu trùng lặp tin tức.
   - `test_github_trending_html_parsing`: Kiểm tra trích xuất chính xác thẻ HTML GitHub (stars, forks, description, language).
   - `test_rss_feed_parsing` & `test_atom_feed_parsing`: Kiểm tra bóc tách XML RSS 2.0 và Atom 1.0 kèm làm sạch HTML summary.
2. **Lưu trữ & Telegram Bot (`tests/storage_and_bot_test.rs`)**:
   - `test_sqlite_storage_lifecycle_and_crud`: Kiểm thử toàn bộ vòng đời SQLite (init, save, save_batch, deduplication, search, count).
   - `test_subscriber_management_and_stats`: Đảm bảo logic đăng ký/hủy đăng ký nhận tin của người dùng.
   - `test_json_export_and_import`: Kiểm tra tính toàn vẹn khi export và restore dữ liệu JSON.
   - `test_telegram_message_formatting`: Kiểm tra HTML card formatting và cơ chế chunking tin nhắn không bao giờ vượt quá **4096 ký tự**.
3. **Bảo mật & Ngoại lệ Edge Cases (`tests/qa_verification_test.rs`)**:
   - `test_html_escape_security`: Kiểm tra ngăn chặn HTML/XSS injection khi render tin tức người dùng.
   - `test_sqlite_sql_injection_and_special_chars`: Kiểm tra bảo mật chống SQL Injection với các chuỗi độc hại và hỗ trợ tiếng Việt có dấu.
   - `test_sqlite_concurrent_readers_and_writers`: Kiểm tra tính an toàn luồng khi có nhiều tác vụ ghi/đọc đồng thời (`Arc<Mutex<Connection>>`).
   - `test_feed_scraper_malformed_xml_handling`: Kiểm tra xử lý lỗi khi RSS XML bị hỏng hoặc thiếu thẻ mà không gây panic chương trình.

---

## 📄 Bản quyền (License)

Dự án được phát triển và kiểm thử bởi nhóm **tech-news-scraper**.  
Mã nguồn mở và phát hành dưới giấy phép [MIT License](https://opensource.org/licenses/MIT).

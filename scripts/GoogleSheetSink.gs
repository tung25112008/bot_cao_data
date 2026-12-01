/**
 * ============================================================================
 *  GoogleSheetSink — Google Apps Script Web App cho tool Tech News Scraper
 * ============================================================================
 *
 *  File này nằm TRONG Google Sheet (Extensions → Apps Script), không phải trên
 *  server. Nhờ vậy phía Rust không cần Google Cloud project, OAuth client hay
 *  service-account JSON — chỉ cần URL của Web App.
 *
 *  NHIỆM VỤ
 *    1. Nhận POST JSON từ tool:  { "secret": "...", "rows": [ {...}, ... ] }
 *    2. Đọc cột A (ID) để biết dòng nào đã có  →  tự chống trùng
 *    3. Chỉ ghi thêm những dòng thật sự mới
 *    4. Trả về:                   { "ok": true, "appended": [...], "skipped": n, "total": n }
 *
 *  VÌ SAO PHẢI CHỐNG TRÙNG Ở ĐÂY
 *    Trên Render Free Tier, file SQLite bị xoá mỗi lần deploy lại. Nếu chỉ dựa
 *    vào SQLite thì sau mỗi lần redeploy tool sẽ coi 30 tin cũ là "mới" và bắn
 *    lại Telegram. Google Sheet thì bền, nên nó là nơi quyết định cuối cùng:
 *    dòng nào sheet đã có  →  tool không thông báo lại.
 *
 *  CÀI ĐẶT (làm 1 lần, ~2 phút)
 *    1. Mở Google Sheet của bạn  →  Extensions  →  Apps Script
 *    2. Xoá code mẫu, dán toàn bộ file này vào, bấm Save (Ctrl+S)
 *    3. (Nên làm) Project Settings  →  Script properties  →  Add property
 *         SHARED_SECRET   =  một chuỗi bí mật bất kỳ, ví dụ  technews-2026-x7Kq
 *       → phải khớp với biến môi trường GOOGLE_SHEET_SECRET bên Rust.
 *    4. Deploy  →  New deployment  →  Select type: Web app
 *         Description:      Tech News Sink
 *         Execute as:       Me
 *         Who has access:   Anyone          ← bắt buộc, nếu không Rust sẽ nhận HTML lỗi đăng nhập
 *       → Deploy  →  copy "Web app URL" (dạng https://script.google.com/macros/s/AKfy.../exec)
 *    5. Dán URL đó vào biến môi trường GOOGLE_SHEET_WEBHOOK_URL của tool.
 *
 *    ⚠️ Mỗi lần sửa code phải Deploy lại (Manage deployments → Edit → Version: New version),
 *       nếu không URL cũ vẫn chạy code cũ.
 *
 *  KIỂM TRA NHANH
 *    - Mở thẳng Web app URL bằng trình duyệt: phải thấy JSON {"ok":true,...}
 *    - Hoặc trong editor chọn hàm `testAppend` → Run → xem sheet có 1 dòng test.
 * ============================================================================
 */

/** Tên tab trong spreadsheet. Đổi ở đây nếu bạn muốn tab khác. */
const SHEET_NAME = 'News';

/** Đúng thứ tự cột mà src/sink/gsheet.rs gửi lên. */
const HEADER = [
  'ID',
  'Title',
  'URL',
  'Source',
  'Author',
  'Score',
  'Comments',
  'Published At',
  'Summary',
  'Category',
  'Scraped At',
];

/** Số dòng tối đa mỗi lần ghi (Apps Script chậm nếu ghi quá nhiều dòng một lúc). */
const MAX_ROWS_PER_WRITE = 500;


/**
 * Nhận dữ liệu từ tool. Đây là entrypoint mà Rust gọi tới.
 */
function doPost(e) {
  try {
    if (!e || !e.postData || !e.postData.contents) {
      return jsonOutput_({ ok: false, error: 'Empty request body' });
    }

    let payload;
    try {
      payload = JSON.parse(e.postData.contents);
    } catch (parseError) {
      return jsonOutput_({ ok: false, error: 'Invalid JSON: ' + parseError });
    }

    const expectedSecret = PropertiesService.getScriptProperties().getProperty('SHARED_SECRET');
    if (expectedSecret && payload.secret !== expectedSecret) {
      return jsonOutput_({ ok: false, error: 'Invalid shared secret' });
    }

    const rows = Array.isArray(payload.rows) ? payload.rows : [];
    if (rows.length === 0) {
      return jsonOutput_({ ok: true, appended: [], skipped: 0, total: 0 });
    }

    // Khoá để hai request đồng thời không đọc/ghi xen kẽ làm trùng dòng.
    const lock = LockService.getScriptLock();
    lock.waitLock(30000);
    try {
      const sheet = getSheet_();
      const existingIds = getExistingIds_(sheet);

      const toWrite = [];
      const appended = [];

      for (let i = 0; i < rows.length; i++) {
        const row = rows[i] || {};
        const id = String(row.id == null ? '' : row.id).trim();
        if (!id) continue;                 // không có ID thì không thể chống trùng
        if (existingIds.has(id)) continue; // đã có trong sheet → bỏ qua
        existingIds.add(id);
        toWrite.push(rowToValues_(row));
        appended.push(id);
      }

      for (let start = 0; start < toWrite.length; start += MAX_ROWS_PER_WRITE) {
        const chunk = toWrite.slice(start, start + MAX_ROWS_PER_WRITE);
        sheet
          .getRange(sheet.getLastRow() + 1, 1, chunk.length, HEADER.length)
          .setValues(chunk);
      }

      return jsonOutput_({
        ok: true,
        appended: appended,
        skipped: rows.length - appended.length,
        total: rows.length,
      });
    } finally {
      lock.releaseLock();
    }
  } catch (err) {
    return jsonOutput_({ ok: false, error: String((err && err.message) || err) });
  }
}


/**
 * Mở URL bằng trình duyệt để kiểm tra Web App đã deploy đúng chưa.
 */
function doGet() {
  const sheet = getSheet_();
  return jsonOutput_({
    ok: true,
    message: 'Tech News Scraper Google Sheet sink is alive',
    sheet: sheet.getName(),
    rows: Math.max(sheet.getLastRow() - 1, 0),
  });
}


/**
 * Chạy hàm này trong editor để kiểm tra ghi thật vào sheet.
 */
function testAppend() {
  const fake = {
    postData: {
      contents: JSON.stringify({
        rows: [
          {
            id: 'test_' + new Date().getTime(),
            title: 'Test row from Apps Script editor',
            url: 'https://example.com/test',
            source: 'Dev.to',
            author: 'you',
            score: 1,
            comments: 0,
            published_at: new Date().toISOString(),
            summary: 'Nếu bạn thấy dòng này trong sheet thì sink đã hoạt động.',
            category: 'Test',
            scraped_at: new Date().toISOString(),
          },
        ],
      }),
    },
  };

  const result = doPost(fake);
  Logger.log(result.getContent());
}


/** Trả JSON với đúng content type để client parse được. */
function jsonOutput_(obj) {
  return ContentService.createTextOutput(JSON.stringify(obj)).setMimeType(
    ContentService.MimeType.JSON
  );
}


/** Lấy spreadsheet: ưu tiên SPREADSHEET_ID (script độc lập), không thì dùng sheet đang bind. */
function getSpreadsheet_() {
  const id = PropertiesService.getScriptProperties().getProperty('SPREADSHEET_ID');
  if (id) {
    return SpreadsheetApp.openById(id);
  }
  const active = SpreadsheetApp.getActiveSpreadsheet();
  if (!active) {
    throw new Error(
      'Không tìm thấy spreadsheet. Hãy tạo script từ chính Google Sheet (Extensions → Apps Script) ' +
        'hoặc đặt Script property SPREADSHEET_ID.'
    );
  }
  return active;
}


/** Lấy tab theo tên, tạo mới + ghi header + freeze dòng 1 nếu chưa có. */
function getSheet_() {
  const spreadsheet = getSpreadsheet_();
  let sheet = spreadsheet.getSheetByName(SHEET_NAME);

  if (!sheet) {
    sheet = spreadsheet.insertSheet(SHEET_NAME);
  }

  if (sheet.getLastRow() === 0) {
    const headerRange = sheet.getRange(1, 1, 1, HEADER.length);
    headerRange.setValues([HEADER]);
    headerRange.setFontWeight('bold');
    headerRange.setBackground('#1f2937');
    headerRange.setFontColor('#ffffff');
    sheet.setFrozenRows(1);
    sheet.setColumnWidth(1, 190); // ID
    sheet.setColumnWidth(2, 420); // Title
    sheet.setColumnWidth(3, 320); // URL
    sheet.setColumnWidth(9, 480); // Summary
  }

  return sheet;
}


/** Đọc toàn bộ ID đã có ở cột A (bỏ qua header). */
function getExistingIds_(sheet) {
  const set = {};
  const lastRow = sheet.getLastRow();
  if (lastRow < 2) {
    return newSet_(set);
  }

  const values = sheet.getRange(2, 1, lastRow - 1, 1).getValues();
  for (let i = 0; i < values.length; i++) {
    const value = String(values[i][0] == null ? '' : values[i][0]).trim();
    if (value) set[value] = true;
  }
  return newSet_(set);
}


/** Bọc object thành Set có API giống Set thật để code phía trên đọc dễ hiểu. */
function newSet_(backing) {
  return {
    has: function (key) {
      return backing[key] === true;
    },
    add: function (key) {
      backing[key] = true;
      return this;
    },
  };
}


/** Chuyển 1 dòng JSON thành mảng giá trị đúng thứ tự HEADER. */
function rowToValues_(row) {
  return [
    text_(row.id),
    text_(row.title),
    text_(row.url),
    text_(row.source),
    text_(row.author),
    numberOrBlank_(row.score),
    numberOrBlank_(row.comments),
    text_(row.published_at),
    text_(row.summary),
    text_(row.category),
    text_(row.scraped_at),
  ];
}


function text_(value) {
  return value == null ? '' : String(value);
}


function numberOrBlank_(value) {
  if (value == null || value === '') return '';
  const num = Number(value);
  return isNaN(num) ? String(value) : num;
}

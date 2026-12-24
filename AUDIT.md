# Báo cáo Audit Bảo mật & Hiệu năng — Zentra / Vela

> Trạng thái: Hoàn tất toàn bộ Phase 1–5
> Nhánh: `feat/upstream-port-0.11` | Baseline commit: `9c8cbab1`

## 1. Tổng quan kiến trúc

- **Ứng dụng**: Zentra (ứng dụng desktop Tauri 2 cho MetaTrader 5, xây trên thư viện charting Vela).
- **Entry points & luồng dữ liệu**:
  - `desktop/app.ts` (main window) & `desktop/popout-window.ts` (pop-out window) -> `desktop/shell/workspace.ts` (`installChartWindow`, `buildDesktopWorkspace`).
  - `src-tauri/src/main.rs`: khởi tạo Tauri IPC (`read_preset`, `write_preset`, `remove_preset`, `news_calendar`, `notify`, `relay_token`), spawn 2 WebSocket/TCP relay cho MT5 (`mt5_bridge.rs` cổng `18765/18766` và `18767/18768`), và MCP HTTP server (`agent.rs` mặc định `127.0.0.1:18769`).
  - `src-tauri/src/journal.rs`: lưu/đọc `journal.json` và ảnh chụp `shots/`, kèm migrate 1 lần từ SQLite `journal.db` cũ.
  - `desktop/indicators/script/runtime.ts`: biên dịch và chạy script người dùng/agent bằng `new Function` trong Web Worker (`worker.ts`, `backtest-worker.ts`).
  - `desktop/agent/`: nhận sự kiện `agent://request` từ `agent.rs` và thực thi các tool MCP (đọc chart/bars/logs, sửa script/preset, chạy backtest/sweep, thao tác UI; chặn mở Trade panel).
- **Không có web server / DB tập trung**: Toàn bộ giao tiếp mạng nội bộ chạy trên `127.0.0.1` (MT5 bridge + MCP HTTP), kết nối ngoài chỉ có Telegram Bot API (`api.telegram.org`), News feed (`nfs.faireconomy.media`), và Binance/exchange provider tùy chọn trong `src/data/providers/`.

## 2. Baseline (đo thực tế trước khi sửa)

### 2.1. Gate & Tests
| Check | Kết quả | Thời gian | Ghi chú |
| --- | --- | --- | --- |
| `npm run typecheck` | Pass (exit 0) | 6.89 s | `tsc --noEmit` |
| `npm run lint` | Pass (exit 0) | 45.32 s | `eslint .` + `lint-css.mjs` (29 file sạch, 35 file không có vi phạm mới / 153 baseline) |
| `npm test` (`vitest run`) | Pass (exit 0) | 34.77 s (wall 35.75 s) | 354 test files, 3505 tests passed |
| `cargo test --manifest-path src-tauri/Cargo.toml` | Pass (exit 0) | 2.34 s (wall 8.42 s) | 36 passed, 0 failed |
| `npm run build` | Pass (exit 0) | 18.36 s | `@luxalgo/vela-ui` + `tsup` |
| `npm run desktop:web:build` | Pass (exit 0) | 1.02 s (Vite 605 ms) | 738 modules transformed |

### 2.2. Kích thước Bundle & Artifacts
- **`dist/` (thư viện, các file lớn nhất)**:
  - `dist/vela.global.js`: `2586.0 kB` (gzip `603.5 kB`)
  - `dist/workspace.cjs`: `2353.4 kB` (gzip `585.9 kB`)
  - `dist/index.cjs`: `1800.1 kB` (gzip `440.5 kB`)
  - `dist/vela.global.min.js`: `1360.5 kB` (gzip `382.9 kB`)
  - `dist/chunk-TYOY7CQZ.js`: `1320.0 kB` (gzip `332.0 kB`)
  - `dist/widget.cjs`: `571.4 kB` (gzip `134.5 kB`)
- **`desktop/dist/assets/` (desktop web bundle — cảnh báo chunk > 500 kB)**:
  - `desktop/dist/assets/popout-CWEDobaX.js`: **`2873.2 kB`** (Vite báo `2,942.15 kB` / gzip **`824.6 kB`**, Vite `850.88 kB`) — chunk dùng chung giữa `main` và `popout` chứa toàn bộ UI, CodeMirror, backtest, strategy canvas, journal, agent.
  - `desktop/dist/assets/main-ngG2a77i.js`: `148.3 kB` (gzip `49.3 kB`)
  - `desktop/dist/assets/backtest-worker-BLbQ_G6L.js`: `39.4 kB` (gzip `14.4 kB`)
  - `desktop/dist/assets/worker-CAjN8wnL.js`: `7.8 kB` (gzip `3.2 kB`)

### 2.3. Scanners (CVE, Secrets, SAST)
- **`npm audit --omit=dev`**: `0` lỗ hổng.
- **`npm audit` (bao gồm devDependencies)**: `16` lỗ hổng (`1 critical`: `cross-spawn`; `4 high`: `brace-expansion`, `js-yaml`, `undici`, `vite`; `10 moderate`; `1 low`). Toàn bộ nằm ở toolchain dev/build.
- **`cargo audit` / `gitleaks` / `semgrep`**: Không đo được (tool không cài đặt sẵn trên máy).
- **Secret scan (`git log -p --all`)**: `.env` từng commit = `0`; `AKIA` = `0`; `-----BEGIN ... PRIVATE KEY-----` = `0`; regex `api_key`/`secret`/`token` = `0`.
- **SAST**: Dùng `eslint` (pass) + rà soát thủ công toàn bộ sink `innerHTML`/`new Function`/IPC/WS/HTTP.
- **HTTP endpoint p50/p95 & DB slow query**: N/A — desktop app, không có backend HTTP server hay database tập trung.

### 2.4. Micro-benchmark hiệu năng runtime (Node v24.22.1, ≥20 lần chạy sau 3 warmup)
| Benchmark | p50 (ms) | p95 (ms) | Heap sau chạy (MB) | Ghi chú |
| --- | --- | --- | --- | --- |
| `runScript_100k_bars` (prepare+compile+exec EMA) | 3.396 | 8.527 | 72.34 (+3.43) | Chạy trong Worker |
| `runPreparedScript_100k_bars` (exec only) | 2.049 | 5.369 | 36.41 (-1.43) | Tái dùng `PreparedBars` |
| `runMonteCarlo_500trades_1000runs` | 23.124 | 31.452 | 73.66 (+3.71) | Chạy đồng bộ trên **main thread**; tối đa 5000 runs (~115–160ms+) |
| `formatFixed_200ticks_x1000frames` | 20.410 | 20.851 | 77.25 (+9.80) | Lặp `toFixed` + `stripBidiMarks`/`localizeAscii` mỗi frame |
| `runBacktest_100k_bars_2k_trades` | 34.591 | 36.080 | 145.07 (+84.38) | Chạy đồng bộ trên **main thread** khi chạy backtest đơn / strategy finish |

---

## 3. Phát hiện (Xếp theo mức độ ảnh hưởng)

### Bảo mật (OWASP Top 10 & OWASP LLM Top 10)

| ID | Mức độ | Trạng thái | Vị trí | Bằng chứng | Đề xuất sửa | Rủi ro khi sửa |
| --- | --- | --- | --- | --- | --- | --- |
| SEC-01 | **High** | **Đã sửa** (`Build the drawing line preview from DOM nodes instead of HTML`) | `src/renderers/native/drawings/DrawingSettingsPanel.ts:1365,1612-1627` | `linePreview` từng nội suy `color` trực tiếp vào `innerHTML`, cho phép chèn `<img onerror=...>` từ `style.lineColor`. Test XSS tái hiện pass trước/sau khi sửa. | Đã chuyển `linePreview` sang `document.createElementNS` + `setAttribute` và `preview.replaceChildren(...)`. | Đã kiểm chứng qua 4-way gate. |
| SEC-02 | **High** | **Đã sửa một phần (defense-in-depth)** (`Remove network and storage access from script workers`) | `desktop/indicators/script/lockdown.ts`, `worker.ts`, `backtest-worker.ts` | Đã thêm `lockDownScope` chặn `fetch`, `XMLHttpRequest`, `WebSocket`, `EventSource`, `BroadcastChannel`, `indexedDB`, `caches`, `importScripts`, `Worker`, `SharedWorker`, `WebTransport`, `RTCPeerConnection` trên worker scope trước khi chạy script (`test/desktop-script-lockdown.test.ts` pass 3/3). | **Còn tồn đọng:** `import()` động và truy cập same-origin vẫn khả dụng ở cấp JS; giải pháp triệt để phụ thuộc CSP (SEC-04) hoặc opaque-origin sandbox (nằm ở mục Cần quyết định). | Đã kiểm chứng qua 4-way gate. |
| SEC-03 | **High** | Nghi ngờ | `desktop/trading/trade-display.ts:99-107`, `desktop/lib/telegram.ts:30-37` | Khi `telegramChat === ''`, `telegramTarget()` gọi `findTelegramChat(token)` lấy **chat cuối cùng nhắn cho bot** trong `getUpdates` rồi lưu vĩnh viễn làm `telegramChat`. Bất kỳ người lạ nào tìm thấy username bot Telegram và gửi tin trước khi chủ tài khoản bấm kết nối sẽ chiếm quyền nhận toàn bộ thông báo lệnh, số dư/equity, `/positions`, `/trades`, `/alerts`, `/chart`. | Dùng mã ghép nối một lần (`/start <nonce>` sinh cục bộ) trong `findTelegramChat`, hoặc chỉ ghép khi message khớp `/start <code_ghép_nối>` (cần xem xét UX ghép nối với người dùng). | Trung bình — thay đổi luồng ghép nối Telegram cho người dùng mới. |
| SEC-04 | **High** | Nghi ngờ (cần Tauri runtime) | `src-tauri/tauri.conf.json:12-15` | Không cấu hình `app.security.csp` trong khi bật `"withGlobalTauri": true`. Mọi XSS trong webview đều gọi được toàn bộ Tauri IPC (`relay_token`, `agent_token`, `write_preset`, `journal_write`). | Thêm `app.security.csp` chặt chẽ (chặn inline script, giới hạn `connect-src` tới `127.0.0.1`/Telegram/Binance/feed cần thiết). **Không tự sửa ở Phase 4 nếu không chạy được Tauri desktop runtime để kiểm chứng.** | Cao nếu thiếu domain/scheme trong CSP làm gãy app Tauri thực tế. |
| SEC-05 | **High** | **Đã sửa** (`45e91d04`) | `src-tauri/src/mt5_bridge.rs` | Đã bổ sung `WebSocketConfig` (1 MiB message/frame), `read_terminal_line` (64 MiB), `MAX_CLIENTS` (64), `MAX_PENDING` (4096 trả `busy`). 4 unit test mới + `cargo test` (40/40) pass. | Đã sửa. Ghi nhận rủi ro tồn đọng: `unbounded_channel` nội bộ chưa thay sang bounded theo phạm vi Phase 4. | Đã kiểm chứng qua `cargo test` & 4-way gate. |
| SEC-06 | **High** | Đã xác nhận một phần (`allows_local_and_app_origins`) | `src-tauri/src/mt5_bridge.rs:63-77,295-300,373-380,405-428` | `check_origin` cho phép mọi `http(s)://localhost:*`, `127.0.0.1:*`, `[::1]:*`, `*.localhost` VÀ bỏ qua khi thiếu `Origin` (`_ => Ok(res)`), trong khi `read_ops` (`deals`, `positions`, `orders`, `info`, `snapshot`, `bars`, `symbols`) & `subscribe` **không cần `token`**. Bất kỳ tab trình duyệt nào chạy trên `localhost` khác (vd dev server bên thứ 3) đều có thể đọc lịch sử giao dịch và vị thế MT5. Ngoài ra terminal TCP `18765`/`18767` không xác thực và cho phép kết nối mới có `deals: true` thay thế bridge cũ (`:212`). | Siết `check_origin` từ chối request thiếu `Origin` hoặc khác origin Zentra (`tauri://`, `localhost:5191`/`5190`); yêu cầu `relay_token` cho cả `read_ops` (vì `workspace.ts:70,112` đã gửi sẵn `?token=`). **Lưu ý: test `tokenless_client_reads_but_cannot_trade` trong `mt5_bridge.rs` cố ý cho phép app local đọc không token -> cần người dùng quyết định đổi hành vi này hay giữ.** | Trung bình-Cao (có thể ảnh hưởng tool/script bên ngoài đang đọc bridge không token). |
| SEC-07 | **Medium-High** | Nghi ngờ | `src-tauri/src/agent.rs:130,144,198-209,268-300` | 1) `Mcp-Session-Id` không được đăng ký/xác thực: client có bearer token có thể giả mạo hoặc bỏ trống session ID để sửa/xóa script agent của session khác (`tools-scripts.ts:23` cho `owner === undefined`); 2) Không giới hạn số kết nối HTTP đồng thời, không đặt timeout đọc header/idle trên `hyper` (`serve_connection`), và `Pending::map` không giới hạn kích thước (tối đa 600s/slot). | Lưu tập session hợp lệ được cấp từ `initialize` (hoặc cấp/buộc `Mcp-Session-Id`), giới hạn số kết nối đồng thời + `MAX_PENDING` + HTTP header read timeout. | Thấp-Trung bình (cần giữ tương thích client MCP khi Zentra restart nếu cần). |
| SEC-08 | **Medium** | **Đã sửa** (`Refuse agent sweeps with too many combinations`) | `desktop/algo/sweep.ts:12`, `desktop/agent/tools-backtest.ts:165-168` | Repro xác nhận `backtest_sweep` từng chấp nhận `10,000,200,001` tổ hợp. Đã thêm `MAX_SWEEP_COMBINATIONS = 100_000`, guard tràn `Infinity` trong `rangeSpec`/`rangeValues`/`combinationAt`/`neighborMedian`, kiểm tra trước khi tải bars. | Đã sửa và kiểm chứng bằng unit test tái hiện (`test/desktop-agent-sweep.test.ts`). | Đã kiểm chứng qua 4-way gate. |
| SEC-09 | **Medium** | **Đã sửa phần race/curl** (`Write presets and the journal through unique temp files; bound the news download`) | `src-tauri/src/main.rs:25-39,65,78`, `src-tauri/src/journal.rs:66-69` | Đã thay `*.json.tmp` cố định bằng `atomic_write` (PID + `AtomicU64`), thêm `--max-filesize 10485760` cho `curl` ở `news_calendar`, và unit test `atomic_write_replaces_content_and_leaves_no_tmp_files`. **Chưa thêm giới hạn byte** cho preset/journal/shot (tránh mất dữ liệu người dùng — xem mục 5). | Đã sửa phần race và curl limit. | Đã kiểm chứng qua `cargo test` (41/41) và 4-way gate. |
| SEC-10 | **Medium** | Nghi ngờ | `packages/vela-ui/src/components/glyph-select.ts:209,236`, `bar-chart.ts:185`, `src/renderers/native/chrome/AttributionMark.ts:124` | `glyph-select` nội suy `o.label` không escape vào `innerHTML`; `bar-chart` nội suy `d.tone` vào `data-tone="${tone}"`. Hiện caller truyền hằng số tĩnh, nhưng rủi ro nếu nhận dữ liệu động về sau. | Escape XML/HTML cho `o.label` và `tone` (hoặc dùng DOM `textContent` / `setAttribute`). | Thấp. |
| SEC-11 | **Medium** | Nghi ngờ | `desktop/agent/tools-scripts.ts:22-24,57-62,75-127`, `desktop/agent/tools-ui.ts` | Excessive Agency (OWASP LLM): Agent MCP có thể tự ý sửa/xóa preset chiến lược (`save_preset`/`delete_preset`), sửa/xóa script có `owner === undefined`, và chạy code JS chưa lưu qua `backtest` mà không qua bước xác nhận của người dùng (Trade panel bị chặn đúng ở `tools-ui.ts:229`). | Phân quyền rõ hơn (`owner === undefined` không cho xóa/ghi đè bừa bãi hoặc gắn tag rõ), cân nhắc confirmation gate với hành động phá hủy/chạy code chưa lưu (cần quyết định UX). | Trung bình (có thể đổi workflow agent hiện tại). |
| SEC-12 | **Medium** | Nghi ngờ | `desktop/trading/guard.ts:63-95,192,216`, `desktop/trading/trade-panel.ts:693-694,876` | Trading guards chỉ chạy phía client UI; fail-open khi feed tin tức lỗi tải hoặc `!snap`, và `above-max` không khóa nút đặt lệnh. | Ghi nhận để người dùng quyết định chính sách fail-closed vs fail-open (tránh vô tình chặn giao dịch thật khi feed tin lỗi). | Cao (thay đổi hành vi nghiệp vụ giao dịch). |
| SEC-13 | **Low-Medium** | Nghi ngờ | `desktop/agent/chip.ts:48-50`, `desktop/agent/log.ts:29-42`, `desktop/lib/relay.ts:8,14`, `desktop/trading/trade-display.ts:39,71` | `chip.ts` hiển thị bearer token trực tiếp trong DOM; `relayUrl` truyền `relay_token` qua WS query string `?token=`; `get_logs` thu thập toàn bộ `console.warn`/`error`; `telegramToken` lưu plaintext trong `localStorage`. | Lọc/mask chuỗi token nhạy cảm trong `agent/log.ts` trước khi trả qua `get_logs`. | Thấp. |
| SEC-14 | **Low** | **Bỏ qua (cần quyết định)** | `package-lock.json` (devDependencies) | `npm audit` báo 16 CVE ở devDependencies (`cross-spawn` critical, `vite`/`undici`/`js-yaml`/`brace-expansion` high); `npm audit --omit=dev` = 0. `npm audit fix --dry-run` thoát mã 1 và đòi nâng major `minimatch` (`10.2.5 => 11.0.13`). | Không tự chạy `npm audit fix --force` hay nâng major theo giới hạn. Cần user duyệt nâng major/cập nhật toolchain dev. | Trung bình nếu nâng major dependency. |

### Hiệu năng & Bundle

| ID | Mức độ | Trạng thái | Vị trí | Bằng chứng | Đề xuất sửa | Rủi ro khi sửa |
| --- | --- | --- | --- | --- | --- | --- |
| PERF-01 | **High** | **Đã sửa (lazy-load code editor)** (`7691acf8`) | `desktop/shell/code-editor.ts`, `desktop/shell/code-editor-cm.ts`, `test/desktop-code-editor.test.ts` | Phân tích sourcemap `popout-*.js.map` (`7558.0 kB` nguồn gốc) cho thấy CodeMirror + Lezer chiếm **`1274.4 kB`** (xem bảng mục 2.2). Đã tách `code-editor-cm.ts` nạp động qua `import()` khi mở Script panel, giữ nguyên chữ ký `createCodeEditor`. Chunk khởi động chung giảm từ **`2,942.15 kB` (`850.88 kB` gzip)** xuống **`2,432.88 kB` (`680.00 kB` gzip)** (**−509.27 kB / −17.3% raw**, **−170.88 kB / −20.1% gzip**), sinh lazy chunk `code-editor-cm` `507.96 kB` (`170.11 kB` gzip). | Đã kiểm chứng bằng unit test (`2/2`), 4-way gate, và trình duyệt thực (`http://localhost:5191`: `.cm-editor` hiển thị `624×510`, gõ `// test` cập nhật nội dung & bật nút Save, 0 lỗi console/mạng). | Đã kiểm chứng đầy đủ. |
| PERF-02 | **High** | **Đã xác nhận** (micro-bench) | `desktop/shell/backtest-panel.ts:2986,3005`, `desktop/algo/monte-carlo.ts:243`, `desktop/algo/run-backtest.ts:103`, `desktop/indicators/script/engine.ts:265` | `runMonteCarlo` (p50 `23.1 ms` ở 500 trades × 1000 runs, lên tới >150ms ở 5000 runs) và `runBacktest` (p50 `34.6 ms`, +`84.4 MB` heap ở 100k bars) chạy **đồng bộ trên main UI thread**, gây khựng giao diện. | Đưa `runMonteCarlo` và `runBacktest` vào worker (tái dùng `backtest-worker.ts` hoặc `script` worker) để giải phóng main thread. | Trung bình — cần giữ API async sạch sẽ và test kỹ các panel caller. |
| PERF-03 | **Medium** | Nghi ngờ | `desktop/indicators/script/engine.ts:98-132` | `createScriptRunner` clone toàn bộ mảng `bars` qua `postMessage` mỗi lần chạy script (không cache `barsKey` như `backtest-runner.ts`), và `backtest-runner.ts:375-428` `terminate()` toàn bộ pool khi 1 job timeout/cancel. | Cache `barsKey` trong `worker.ts` giống `backtest-runner.ts` để tránh clone `bars` lặp lại khi đổi input script. | Thấp. |
| PERF-04 | **Medium** | Nghi ngờ | `src/renderers/native/NativeRenderer.ts:1404-1445,3053-3064`, `Canvas2dBackend.ts:83-86,288-295,621-646`, `src/core/format/numbers.ts:16-57`, `paint.ts:193` | 1) `playIntro`/`fadeInModels` và `Animator.loop` có thể chạy `rAF` khi chart ẩn (chỉ `renderFrame` check visibility); 2) `Canvas2dBackend` cấp phát object `{...pane, scale}` và `{x,y}`/`[6,4]` mỗi frame; 3) `numberFormats`, `symbolCache`, `MarkIconRaster.cache` dùng `Map` không giới hạn kích thước. | Bỏ qua/tạm dừng `rAF` khi hidden, tái dùng mảng/object tĩnh (`DASH_ARRAY`, `EMPTY_ARRAY`, scratch rect/point), và đặt cap/LRU đơn giản cho cache `Map`. | Thấp-Trung bình — tránh làm lệch visual canvas. |
| PERF-05 | **Medium** | Nghi ngờ | `src/data/providers/mt5/Mt5Provider.ts:265-287,316-360`, `desktop/trading/trade-lines.ts:174`, `desktop/trading/trade-feed.ts:54` | `Mt5Provider.dispose()` không clear `statusListeners`/`accountListeners` hay gỡ handler WS; `getSymbolInfo` không cache; `fetchBars` phân trang tuần tự; `trade-lines.ts:174` `JSON.stringify` toàn bộ vị thế/lệnh mỗi tick. | Dọn dẹp listeners & WS callbacks trong `dispose()`, tránh `JSON.stringify` lặp trong `trade-lines.ts`. | Thấp. |
| PERF-06 | **Low-Medium** | Nghi ngờ | `desktop/mt5/ZentraBridge.mq5:252,476,590`, `src-tauri/src/power.rs:75-85` | `ZentraBridge.mq5` dùng `Sleep(10)`/`Sleep(100)` block `OnTimer`; `power.rs` quét process O(N^2) đồng bộ trên IPC thread. | Chuyển `power_saving`/`agent_cpu_sample` sang `spawn_blocking` và tối ưu map lookup O(N). | Thấp. |

---

## 4. Nhật ký sửa

1. **SEC-01 (`src/renderers/native/drawings/DrawingSettingsPanel.ts`, `test/drawings-settings-panel.test.ts`)**:
   - Tái hiện: truyền `lineColor: 'red"/><img src=x onerror="window.__x=1">'` vào `trendline` làm `preview.querySelectorAll('img')` trả về 1 node trước khi sửa.
   - Sửa: dựng `<svg>`/`<path>` bằng `createElementNS` + `setAttribute` và thay `preview.innerHTML = ...` bằng `preview.replaceChildren(...)`.
   - Kiểm chứng: `typecheck`, `lint`, `vitest` (354 files, 3506 tests), `npm run build` pass. Commit: `0fde2c7a`.
2. **SEC-05 (`src-tauri/src/mt5_bridge.rs`)**:
   - Sửa: thêm `WebSocketConfig` (1 MiB message/frame), `read_terminal_line` (64 MiB), `MAX_CLIENTS` (64), `MAX_PENDING` (4096, trả `error: "busy"`).
   - Kiểm chứng: 4 unit test mới + `cargo test` (40/40) + 4-way gate pass. Commit: `45e91d04`.
   - Rủi ro tồn đọng: `unbounded_channel` nội bộ chưa thay sang bounded (theo phạm vi đã chốt).
3. **SEC-08 (`desktop/algo/sweep.ts`, `desktop/algo/oos.ts`, `desktop/agent/tools-backtest.ts`, `test/desktop-agent-sweep.test.ts`)**:
   - Tái hiện: `backtest_sweep` gọi `sweeper.sweep` với `10^10` tổ hợp trước khi sửa.
   - Sửa: thêm `MAX_SWEEP_COMBINATIONS = 100_000`, chặn trước khi load bars, và thêm guard `!Number.isFinite(len)` cho `rangeValues`/`combinationAt`/`neighborMedian`.
   - Kiểm chứng: `test/desktop-agent-sweep.test.ts` (3/3) + 4-way gate pass. Commit: `93750644`.
4. **SEC-02 (`desktop/indicators/script/lockdown.ts`, `worker.ts`, `backtest-worker.ts`, `test/desktop-script-lockdown.test.ts`)**:
   - Sửa (defense-in-depth): tạo `lockDownScope` đóng băng `undefined` cho 12 network/storage globals trên `globalThis` của `worker.ts` và `backtest-worker.ts` trước khi đăng ký `onmessage`.
   - Kiểm chứng: `test/desktop-script-lockdown.test.ts` (3/3) + 4-way gate pass. Commit: `deac4ec2`.
   - Rủi ro tồn đọng: dynamic `import()` và same-origin vẫn có thể truy cập; cần CSP (SEC-04) hoặc opaque-origin sandbox để cô lập hoàn toàn.
5. **SEC-09 (`src-tauri/src/main.rs`, `src-tauri/src/journal.rs`)**:
   - Sửa: thêm helper `atomic_write` dùng file `.tmp` duy nhất theo PID + `AtomicU64` cho `write_preset` & `journal_write`, và thêm `--max-filesize 10485760` cho `curl` trong `news_calendar`. (Không đặt giới hạn kích thước ghi để tránh mất dữ liệu người dùng).
   - Kiểm chứng: unit test `atomic_write_replaces_content_and_leaves_no_tmp_files` + `cargo test` (41/41) + 4-way gate pass. Commit: `65318d05`.
6. **PERF-01 (`desktop/shell/code-editor.ts`, `desktop/shell/code-editor-cm.ts`, `test/desktop-code-editor.test.ts`)**:
   - Đo sourcemap `popout-*.js.map` (tổng `7558.0 kB` sourcesContent, top 15): `src/renderers` 1471.5 kB (19.5%), `src/core` 1214.8 kB (16.1%), `packages/vela-ui` 682.2 kB (9.0%), `src/widget` 600.5 kB (7.9%), `@codemirror/view` 492.6 kB (6.5%), `src/workspace` 316.3 kB (4.2%), `shell/backtest-panel.ts` 215.3 kB (2.8%), `@codemirror/state` 143.9 kB (1.9%), `src/data` 127.0 kB (1.7%), `@codemirror/language` 94.9 kB (1.3%), `@codemirror/autocomplete` 87.9 kB (1.2%), `@lezer/common` 84.1 kB (1.1%), `@codemirror/commands` 82.7 kB (1.1%), `@lezer/javascript` 79.0 kB (1.0%), `shell/backtest-charts.ts` 72.4 kB (1.0%). Tổng CodeMirror + Lezer = `1274.4 kB`.
   - Sửa: tách `mountCodeEditor` sang `code-editor-cm.ts` nạp qua `import('./code-editor-cm')` khi `createCodeEditor` được gọi lần đầu, đệm `setDoc`/`markLine`/`focus`/`destroy` trước khi chunk tải xong.
   - Kiểm chứng: chunk khởi động giảm `2,942.15 -> 2,432.88 kB` raw (`850.88 -> 680.00 kB` gzip); `test/desktop-code-editor.test.ts` (2/2) + 4-way gate pass; kiểm chứng trình duyệt thực `http://localhost:5191` (`.cm-editor` 624×510, gõ `// test` thành công, 0 lỗi). Commit: `7691acf8`.
7. **SEC-14 (bỏ qua)**: `npm audit fix --dry-run` báo cần nâng major `minimatch` (`10.2.5 => 11.0.13`) và exit 1 -> bỏ qua theo giới hạn.
8. **Phase 5 — Review diff độc lập (`desktop/algo/backtest-runner.ts`, `src-tauri/src/agent.rs`, `desktop/shell/code-editor.ts`)**:
   - Subagent review `git diff 9c8cbab1..HEAD` phát hiện 2 điểm Medium (`backtest-runner.ts` chưa chặn `Infinity` từ `sweepCount`; `agent.rs` `write_token` còn dùng `.tmp` cố định) và 1 điểm Low (`code-editor.ts` nuốt lỗi nạp lazy chunk). Không có vi phạm ranh giới kiến trúc.
   - Đã sửa cả 3 điểm, chạy lại `cargo test` (41/41), `typecheck` (6.38s), `lint` (28.31s), `vitest` (34.45s, 356 files / 3512 tests), `npm run build` (18.56s), `desktop:web:build` (0.96s), và micro-benchmark sau sửa (không hồi quy). Commit: `Guard non-finite sweep ranges, atomic token writes and editor load errors`.

---

## 5. Không làm / Cần quyết định

1. **SEC-04 & SEC-02 đầy đủ (`src-tauri/tauri.conf.json` thiếu CSP + cô lập hoàn toàn script worker)**:
   - Lý do chưa sửa: Không thể kiểm chứng CSP trên Vite dev server (`localhost:5191`), cần chạy binary Tauri thật (`npm run desktop`). Việc cô lập triệt để `new Function` (chặn cả dynamic `import()` và same-origin) đòi hỏi quyết định kiến trúc (CSP chặt + opaque-origin worker hoặc engine tách biệt như QuickJS).
   - **Đề xuất CSP tham khảo cho `app.security.csp`** (cần test trên Tauri runtime):
     `default-src 'self'; script-src 'self'; connect-src 'self' ipc: http://ipc.localhost ws://127.0.0.1:* https://api.telegram.org; img-src 'self' data: blob: https://crypto-icons.ledger.com; style-src 'self' 'unsafe-inline'; worker-src 'self' blob:;`
2. **SEC-06 (`mt5_bridge.rs` cho phép app local đọc không cần token & terminal TCP không auth)**: Hiện có unit test `tokenless_client_reads_but_cannot_trade` xác nhận đây là hành vi thiết kế có chủ đích. Yêu cầu token cho `read_ops` hoặc xác thực EA terminal (phải sửa cả `.mq5`) sẽ đổi hành vi/giao thức — cần user quyết định.
3. **SEC-03 (Telegram pairing race)**: Khắc phục bằng mã ghép nối một lần (`/start <code_ghép_nối>`) sẽ đổi luồng thiết lập bot Telegram cho người dùng mới — cần user quyết định.
4. **SEC-07 (`agent.rs` theo dõi `Mcp-Session-Id` & giới hạn kết nối HTTP)**, **SEC-11 (Agent confirmation gates)**, **SEC-12 (Trading guard fail-open)**: Các thay đổi hành vi nghiệp vụ/UX cần user quyết định.
5. **SEC-09 (giới hạn byte cho preset/journal/shots)**, **SEC-10 & SEC-13 (mức Low)**, **SEC-14 (devDependency CVEs cần nâng major `minimatch` 10→11)**: Không tự động áp dụng để tránh mất dữ liệu người dùng hoặc phá toolchain dev.
6. **PERF-02 (chuyển `runMonteCarlo` & single `runBacktest` sang worker pool)**, **PERF-03/04/05/06**: Chưa sửa ở đợt này; **PERF-02 là hạng mục tối ưu hiệu năng nên làm tiếp theo** vì đã có số đo thực tế chặn main thread (`23–150+ ms` cho Monte Carlo, `34.6 ms` + `84.4 MB` heap cho backtest 100k bars).

---

## 6. Trạng thái phiên

- **Hoàn thành**: Toàn bộ Phase 1–5 (7 commit trên nhánh `feat/upstream-port-0.11`, chưa push; `AUDIT.md` giữ untracked).
- **Trạng thái**: Sẵn sàng bàn giao báo cáo cuối và các hạng mục cần người dùng quyết định.

# rcjob 總計畫

## 目的

在 macOS 上把多個本機目錄依各自的方向同步到雲端（首要目標為 Google Drive），工具本身輕量、不常駐背景、執行完就結束。

rclone 本身符合「輕量、不常駐」，但它的 `rclone.conf` 只記錄遠端（帳號授權），不記錄「哪些目錄、用什麼方向、同步到哪裡」；combine 遠端也無法分別設定每個目錄的方向。官方自 2018 年起就有類似需求（GitHub issue #2697、論壇 "Stored options aka jobs"），至今未實作。因此 `rcjob`（rclone job 的縮寫）在官方 rclone 執行檔外面包一層獨立 CLI，補上「同步工作清單」。

## 方案評估與取捨

| 方案 | 不採用的原因 |
|---|---|
| Google Drive for desktop | 肥大且常駐背景 |
| 直接使用 rclone | 沒有同步工作清單，每個目錄都要手打完整指令 |
| crop、f1nnix/rc 等既有包裝工具 | 已停止維護（crop 最後更新 2021 年、GPL-3.0；f1nnix/rc 最後更新 2018 年、未標示授權） |
| FreeFileSync、RcloneView | GUI 工具，不符合 CLI 需求 |
| fork rclone | 維護成本過高 |

## 使用情境

| 角色 | 時機 | 要完成的結果 |
|---|---|---|
| 使用者 | 新增一個要同步的目錄 | `rcjob add <本機目錄> <遠端> --oneway\|--copy\|--twoway`，設定自動寫入設定檔 |
| 使用者 | 查看目前的工作 | `rcjob list` 列出每個工作的名稱、方向、路徑與雙向同步狀態 |
| 使用者 | 全部同步一次 | `rcjob`：依各自方向逐一呼叫 rclone，結束後輸出摘要並退出 |
| 使用者 | 確認不會誤刪 | `rcjob --dry-run`：每個 rclone 呼叫都加 `--dry-run`，不做任何變更 |
| 使用者 | 移除工作或讓雙向工作重建基準 | `rcjob remove <工作>`、`rcjob reset <工作>` |
| 排程或腳本 | 定期呼叫 rcjob | 依穩定結束碼判斷成功、失敗、鎖衝突或環境錯誤 |

## 已確認需求

- **呼叫官方 rclone**：所有同步由官方 rclone 執行檔完成；rcjob 不含 rclone 程式碼、不常駐、不排程。
- **三種方向**：
  - 單向 `--oneway` → `rclone sync`，遠端變成與本機相同，會刪除遠端多出的檔案。
  - 單向 `--copy` → `rclone copy`，只新增與更新、不刪除。
  - 雙向 `--twoway` → `rclone bisync`；第一次執行必須加 `--resync`，rcjob 記錄每個雙向工作是否已初始化。
- **雙向衝突處理**：預設兩份都保留（rclone `--conflict-resolve none`，改名為 `.conflict1`／`.conflict2`），每次雙向同步後列出本機目錄中的衝突檔供使用者處理；每個工作可在新增時改用 `newer`、`older`、`larger`、`smaller`、`path1`、`path2` 自動挑選，輸掉的一份只改名、不刪除。
- **`--dry-run` 為一級功能**：所有會呼叫 rclone 的操作都支援試跑。
- **設定檔**：放在 `~/.config/rcjob/`（JSON 格式）。
- **路徑可含空格**：參數直接傳給 rclone 程序，不經過 shell。
- **授權**：MIT。rcjob 只呼叫 rclone 執行檔，不含其程式碼，不受 rclone 授權影響（rclone 亦為 MIT）。

## 開發與 SDD 規範

依 [AGENTS.md](../../AGENTS.md) 與[開發標準](../../standards/README.md)：純 Rust、先規格再 BDD／TDD 逐案實作、逐檔 **90% Line Coverage Gate**（`config/coverage.toml`）、[specs/index.md](../../specs/index.md) SHA-256 索引，並配置 GitHub Actions（macOS ARM64 ＋ Linux ARM64）CI 與 tag 發布。直接 Rust 依賴限 `clap`、`serde`、`serde_json`、`libc`，查證見 [dependencies](../../dependencies/README.md)。

## 交付分期與階段順序

| 階段 | 工作目的 | 放行條件 |
|---|---|---|
| **P0：SDD 骨架與規格** | 建立規範、計畫、架構、模組規格、依賴查證 | 文件完成並 commit 至 local git |
| **P1：核心模組 BDD／TDD 實作** | 實作 `tools`、`config`、`rclone`、`runner`、`cli`、`main`，離線整合測試與 GitHub Actions 設定 | `cargo test --locked` 全部通過，Clippy 與 rustfmt 無警告 |
| **P2：Coverage Gate 與索引** | `coverage-run`、`coverage-gate`、`config/coverage.toml`，同步 `specs/index.md` SHA-256 | 逐檔 Line coverage ≥ 90% 且 gate 回傳 0 |
| **P3：真實 rclone 顯式驗收** | 經使用者授權安裝 rclone，以本機路徑及專用 Google Drive 測試目錄執行 `#[ignore]` 顯式測試 | 三種方向、試跑、雙向初始化與衝突提示實測通過 |
| **P4：公開發布** | 推送至公開 GitHub repo（使用者已確認公開），確認 CI 通過後建立 `v0.1.0` Release，並在 homebrew-tap 加入使用預編譯執行檔的 Formula（僅 Apple Silicon macOS） | CI 通過、Release 經使用者授權建立、Formula 通過 `brew style` |

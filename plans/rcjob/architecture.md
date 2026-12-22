# rcjob 系統架構

## 架構總覽

`rcjob` 為單一純 Rust CLI 執行檔。它只做三件事：維護同步工作清單（設定檔）、依清單組出 rclone 參數、逐一啟動官方 rclone 子程序並彙整結果。所有檔案傳輸、比對與雲端授權都由 rclone 負責。

```mermaid
flowchart TD
    User["使用者 / 排程腳本"] --> Main["src/main.rs 程序入口"]
    Main --> CLI["src/cli 參數解析 / 輸出 / 結束碼"]
    CLI --> Config["src/config 工作清單模型 / 驗證 / 讀寫"]
    CLI --> Runner["src/runner 逐一執行工作 / 安全檢查 / 狀態更新 / 衝突提示"]
    Runner --> Config
    Runner --> Rclone["src/rclone 參數組裝 / 版本檢查 / 子程序與訊號"]
    Config --> Atomic["src/tools/atomic_file 0600 原子寫檔"]
    CLI --> Lock["src/tools/file_lock 單實例鎖"]
    Rclone -->|"子程序 argv，不經 shell"| RcloneBin["官方 rclone 執行檔"]
    RcloneBin --> Remote["雲端遠端，如 Google Drive"]
    RcloneBin --> Cache["~/Library/Caches/rclone/bisync 雙向比對狀態"]
    Config --> File["~/.config/rcjob/config.json"]
```

## 模組劃分與責任邊界

| 模組 | 程式位置 | 主要 SDD | 核心責任 | 不負責 |
|---|---|---|---|---|
| `cli` | `src/cli/mod.rs`、`src/lib.rs`、`src/main.rs` | [specs/cli/spec.md](../../specs/cli/spec.md) | 子命令與旗標、設定檔與 rclone 位置的決定順序、文字與 JSON 輸出、結束碼、取得單實例鎖 | 組 rclone 參數、判斷同步安全 |
| `config` | `src/config/mod.rs` | [specs/config/spec.md](../../specs/config/spec.md) | 工作資料模型、設定檔格式與版本、載入驗證、原子儲存、工作名稱規則、JOB 選取規則、路徑正規化 | 呼叫 rclone、輸出格式 |
| `rclone` | `src/rclone/mod.rs` | [specs/rclone/spec.md](../../specs/rclone/spec.md) | 各模式 rclone 參數、`rclone version` 解析與最低版本、子程序執行、中斷訊號處理、可貼上 shell 的指令顯示 | 決定執行哪些工作、修改設定 |
| `runner` | `src/runner/mod.rs` | [specs/runner/spec.md](../../specs/runner/spec.md) | 逐一執行選取的工作：事前安全檢查、雙向初始化流程與狀態寫回、衝突檔掃描、失敗提示、中斷後停止、摘要 | 解析命令列、尋找 rclone |
| `tools` | `src/tools/atomic_file.rs`、`src/tools/file_lock.rs`、`src/tools/mod.rs` | [atomic_file](../../specs/tools/atomic_file/spec.md)、[file_lock](../../specs/tools/file_lock/spec.md) | `0600` 原子寫檔、非阻塞獨佔檔案鎖 | 業務規則 |
| `bin` | `src/bin/coverage-run.rs`、`src/bin/coverage-gate.rs` | [coverage-run](../../specs/bin/coverage-run/spec.md)、[coverage-gate](../../specs/bin/coverage-gate/spec.md) | 逐檔 90% Line coverage 量測與判定 | 正式功能 |

相依方向固定為 `cli → runner → rclone`、`cli/runner → config → tools`；`rclone` 不依賴 `config` 以外的業務模組，`config` 不依賴 `rclone`。新增功能時依責任放入既有模組，或新增模組並在本表與 `specs/` 建立對應規格。

## 核心資料流：`rcjob [run]`

1. `cli` 決定設定檔位置（`--config` → `RCJOB_CONFIG` → `$XDG_CONFIG_HOME/rcjob/config.json` → `~/.config/rcjob/config.json`），由 `config` 載入並驗證。
2. `cli` 解析 JOB 選取（編號、名稱、本機路徑、遠端），取得 `<設定檔>.lock` 獨佔鎖；被占用時立即以結束碼 `4` 結束，不排隊。
3. `cli` 決定 rclone 位置（`--rclone` → `RCJOB_RCLONE` → `PATH`），`rclone` 執行 `rclone version` 取得版本；無法執行時以結束碼 `3` 結束，不執行任何工作。
4. `runner` 依設定順序逐一處理：
   - 事前檢查：本機目錄不存在 → 失敗；單向 `sync` 的本機目錄為空 → 跳過（`--force` 可略過）；雙向工作而 rclone 低於最低版本 → 失敗。
   - 雙向且尚未初始化（非試跑）：先 `rclone mkdir <遠端>`，再以 `--resync --resync-mode newer` 執行 bisync；成功後把 `initialized` 寫回設定檔。
   - 顯示實際指令後啟動 rclone，標準輸出與錯誤直接接到終端機。
   - 雙向成功（非試跑）後掃描本機目錄的衝突檔並提示。
   - 收到 Ctrl-C／SIGTERM 時讓目前的 rclone 收尾，其餘工作不再執行。
5. 輸出摘要，依結果回傳結束碼，釋放鎖。

## 狀態與資料保存

| 資料 | 位置 | 擁有者 | 說明 |
|---|---|---|---|
| 工作清單與雙向初始化狀態 | `~/.config/rcjob/config.json`（`0600`，目錄 `0700`） | rcjob | 格式見 [config 規格](../../specs/config/spec.md#資料契約) |
| 單實例鎖 | `<設定檔路徑>.lock` | rcjob | 只用於互斥，內容不具意義 |
| 雲端授權 | `rclone.conf` | rclone | rcjob 不讀寫 |
| 雙向比對清單與 bisync 鎖 | `~/Library/Caches/rclone/bisync/` | rclone | rcjob 不讀寫；移除工作後殘留不影響其他工作 |

## 安全邊界

- **不經 shell**：所有路徑以獨立 argv 傳給 rclone，含空格、引號或 `$` 的路徑不會被展開。
- **防止誤刪**：
  - `--dry-run` 一路傳給每個 rclone 呼叫。
  - 本機目錄不存在（例如外接硬碟未接上）時不呼叫 rclone。
  - 單向 `sync` 的來源為空時預設不執行，以免清空遠端。
  - 雙向衝突永遠保留兩份，rcjob 固定傳入 `--conflict-loser num`，不允許使用者改成 `delete`。
- **rcjob 管理的旗標不可覆寫**：使用者附加的 rclone 參數不得包含 `--dry-run`、`--resync`、衝突相關等由 rcjob 管理的旗標。
- **單實例**：同一份設定檔同時只允許一個會修改狀態或執行同步的 rcjob。
- **不保存憑證**：rcjob 不讀取、不輸出 `rclone.conf` 或任何 token。

## 擴充點

- 設定檔帶 `version` 欄位且拒絕未知欄位；新增欄位時提高版本並提供讀取舊版的轉換，舊版 rcjob 遇到新版設定檔會拒絕寫入而非靜默丟失資料。
- 每個工作有穩定的 `name`，可作為日後個別紀錄、停用、排程等功能的識別。
- 每個工作的 `rclone_args` 可附加任意非管理旗標（例如 `--exclude`、`--bwlimit`），不需修改程式即可支援 rclone 的其他功能。
- 新增同步模式時只需擴充 `config` 的 `Mode`、`rclone` 的參數組裝與 `runner` 的事前檢查。

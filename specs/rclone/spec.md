# rclone 規格

## 摘要

封裝 rcjob 與官方 rclone 執行檔之間的全部互動：依工作模式組出 rclone 參數、解析 `rclone version` 並判斷雙向同步的最低版本、以子程序執行 rclone（不經 shell）、處理 Ctrl-C／SIGTERM，以及把參數顯示成可直接貼上 shell 的指令。

## 職責與邊界

本目標負責：

- `sync`、`copy`、`bisync`、`mkdir` 的參數組裝與旗標順序。
- 版本字串解析與最低版本常數。
- 啟動 rclone 子程序、等待結束、回報結束碼；中斷訊號的記錄與轉送。
- shell 安全的指令顯示。

本目標不負責：

- 決定執行哪些工作、事前安全檢查、狀態寫回（由 [runner](../runner/spec.md) 負責）。
- 尋找 rclone 執行檔位置（由 [cli](../cli/spec.md#cli-06設定檔與-rclone-位置) 負責）。
- rclone 本身的同步行為（外部契約見 [rclone 查證文件](../../dependencies/rclone.md)）。

## 使用情境

| 使用者或呼叫端 | 使用時機 | 要完成的結果 |
|---|---|---|
| runner | 執行每個工作 | 取得參數、顯示指令、執行並得到結束碼 |
| cli | `run` 開始前 | 確認 rclone 可執行並取得版本 |

## 依賴與前置條件

| 依賴或條件 | 用途 | 無法使用時的結果 |
|---|---|---|
| 官方 rclone 執行檔（[查證文件](../../dependencies/rclone.md)） | 實際同步 | `version` 或 `run` 回傳 `RcloneError::Spawn` |
| [libc](../../dependencies/libc.md) | 安裝訊號處理函式、轉送 `SIGTERM` | 編譯期依賴；僅支援 Unix |
| [config](../config/spec.md) 的 `Job`、`Mode`、`Conflict` | 參數來源 | 編譯期依賴 |

## 引用方式

| 項目 | 內容 |
|---|---|
| 封裝形式 | library 模組 `rcjob::rclone` |
| 加入方式 | `src/lib.rs` 宣告 `pub mod rclone;` |
| 引用方式 | `use rcjob::rclone::{Rclone, SystemRclone, build_args};`，範例見 [examples.md](examples.md) |

## 公開介面

### 公開項目摘要

| 名稱 | 類型 | 用途 | 對應規格 | 必要內部流程 |
|---|---|---|---|---|
| `Flags` | 型別 | 執行旗標：`dry_run`、`verbose` | `RCL-01` | 無 |
| `build_args(job, flags)` | 函式 | 組出工作的 rclone 參數 | `RCL-01` | 無 |
| `mkdir_args(remote)` | 函式 | 組出建立遠端目錄的參數 | `RCL-02` | 無 |
| `Version`、`parse_version(text)`、`MIN_BISYNC` | 型別、函式、常數 | 版本解析與雙向最低版本 | `RCL-03` | 無 |
| `command_line(program, args)`、`shell_quote(arg)` | 函式 | 可貼上 shell 的指令字串與單一參數 | `RCL-04` | 無 |
| `Rclone` | trait | 執行 rclone 的抽象介面（測試接點） | `RCL-05`、`RCL-06` | 無 |
| `SystemRclone` | 型別 | 呼叫真實 rclone 的 `Rclone` 實作 | `RCL-05`、`RCL-06`、`RCL-07` | 子程序等待與訊號轉送 |
| `install_signal_handlers()` | 函式 | 安裝 `SIGINT`／`SIGTERM` 處理函式 | `RCL-07` | 無 |
| `RcloneError` | 型別 | 無法啟動或無法取得版本 | [錯誤與失敗行為](#錯誤與失敗行為) | 無 |

### `build_args(job: &Job, flags: Flags) -> Vec<OsString>`

依 `RCL-01` 回傳不含程式名稱的參數。

### `parse_version(text: &str) -> Option<Version>`

從 `rclone version` 輸出的第一行解析 `vX.Y.Z`；無法解析時回傳 `None`。

### `trait Rclone`

```rust
pub trait Rclone {
    fn program(&self) -> &Path;
    fn version(&mut self) -> Result<String, RcloneError>;
    fn run(&mut self, args: &[OsString]) -> Result<Option<i32>, RcloneError>;
    fn interrupted(&self) -> bool;
}
```

- `program`：顯示指令時使用的程式路徑。
- `version`：執行 `rclone version` 並回傳標準輸出（`RCL-05`）。
- `run`：執行 rclone 直到結束，回傳結束碼；被訊號終止時為 `None`（`RCL-06`）。
- `interrupted`：本次程序是否已收到 Ctrl-C 或 SIGTERM（`RCL-07`）。

### `SystemRclone::new(program: PathBuf) -> SystemRclone`

建立呼叫指定 rclone 執行檔的實作，不檢查檔案是否存在。

## 行為規格

### 公開行為

#### RCL-01：工作參數組裝

行為規則：

- `oneway`：`sync <local> <remote>`。
- `copy`：`copy <local> <remote>`。
- `twoway`：`bisync <local> <remote> --conflict-resolve <conflict> --conflict-loser num --conflict-suffix conflict --resilient --recover`；`initialized` 為 `false` 時再加 `--resync --resync-mode newer`。
- 接著原樣附加工作的 `rclone_args`，最後 `flags.dry_run` 時加 `--dry-run`、`flags.verbose` 時加 `-v`。
- `local` 與 `remote` 各為單一參數，不做任何引號處理或分割。

輸出與副作用：

- 只回傳參數，不執行任何程序。

#### RCL-02：遠端目錄建立參數

行為規則：

- `mkdir_args(remote)` 回傳 `mkdir <remote>`；`flags` 不影響此參數（呼叫端只在非試跑時使用）。

#### RCL-03：版本解析與最低版本

行為規則：

- 取第一行中第一個 `v` 後接 `數字.數字`（可再接 `.數字`）的片段，缺少修訂號時視為 `0`；其後的 `-beta` 等字尾忽略。
- `MIN_BISYNC` 為 `1.66.0`；版本以 (major, minor, patch) 數值比較。

#### RCL-04：指令顯示

行為規則：

- 以程式檔名（不含目錄）開頭，各參數以空白分隔。
- 只含英數字與 `-_./:=@,+%` 的參數原樣顯示；空字串顯示為 `''`；其他參數以單引號包住，內含的單引號寫成 `'\''`。

#### RCL-05：取得版本

行為規則：

- `SystemRclone::version` 執行 `<program> version`，回傳標準輸出文字。

失敗或禁止行為：

- 無法啟動或結束碼非 0 時回傳 `RcloneError::Spawn`，訊息含程式路徑與原因。

#### RCL-06：執行 rclone

行為規則：

- 以 argv 直接啟動 rclone，不經 shell；標準輸入、輸出與錯誤繼承自 rcjob，使 rclone 的進度與訊息直接顯示在終端機。
- 等待子程序結束後回傳結束碼；被訊號終止時回傳 `None`。

失敗或禁止行為：

- 無法啟動時回傳 `RcloneError::Spawn`。

#### RCL-07：中斷處理

適用條件：

- 程序已呼叫 `install_signal_handlers()`（只由正式程式入口呼叫）。

行為規則：

- 收到 `SIGINT` 或 `SIGTERM` 時只記錄「已中斷」，rcjob 本身不立即結束。
- rclone 執行中收到 `SIGTERM` 時，把 `SIGTERM` 轉送給 rclone 子程序一次；`SIGINT` 不轉送（終端機的 Ctrl-C 已送達同一行程群組的 rclone）。
- `interrupted()` 在收到任一訊號後回傳 `true`。

失敗或禁止行為：

- 不得對 rclone 送出 `SIGKILL`，讓 rclone 有機會清除 bisync 鎖檔與暫存狀態。

## 錯誤與失敗行為

| 情境 | 穩定錯誤或結果 | 必要資料 | 副作用與禁止行為 |
|---|---|---|---|
| rclone 無法啟動 | `RcloneError::Spawn` | 程式路徑與系統錯誤 | 無 |
| `rclone version` 結束碼非 0 | `RcloneError::Spawn` | 程式路徑與結束碼 | 無 |
| rclone 結束碼非 0 | `run` 回傳 `Ok(Some(code))` | 結束碼 | 由 runner 判斷 |

## 實作設計

### 實作位置與執行平台

| 項目 | 內容 |
|---|---|
| 程式位置 | `src/rclone/mod.rs`（單元測試位於 `src/rclone/test.rs`） |
| 執行平台與必要能力 | Unix（macOS、Linux）；需要 POSIX 訊號 |

### 必要內部流程與設計約束

#### 子程序等待與訊號轉送

使用於公開入口：

- `SystemRclone::run`

落實規格：

- `RCL-06`、`RCL-07`

必須固定的理由：

- 阻塞式 `wait` 期間無法轉送 `SIGTERM`；直接殺掉子程序會讓 bisync 鎖檔殘留，擋住之後的同步。

```text
spawn rclone（繼承 stdio）
loop:
  if 子程序已結束 → 回傳結束碼
  if 收到 SIGTERM 且尚未轉送 → kill(child, SIGTERM)，標記已轉送
  sleep 50ms
```

### 內部資料與狀態

| 名稱 | 型別或結構 | 生命週期 | 不變條件 |
|---|---|---|---|
| 中斷旗標 | 程序全域 `AtomicBool`（已中斷）與 `AtomicBool`（收到 SIGTERM） | 處理函式設為 `true`，程序結束前不重設 | 處理函式只寫入原子變數 |

### 測試接點

| 要控制的條件 | 接點或替代介面 | 正式環境限制 |
|---|---|---|
| rclone 執行結果與中斷 | `Rclone` trait 的假實作 | `SystemRclone` 行為不得依測試改變 |
| 真實子程序 | `SystemRclone::new` 指向暫存目錄中的假 rclone 程式 | 同上 |

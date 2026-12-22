# cli 規格

## 摘要

定義 `rcjob` 的命令列介面：子命令與旗標、設定檔與 rclone 位置的決定順序、單實例鎖、文字與 JSON 輸出，以及穩定的結束碼。`rcjob` 為一次性執行工具，不常駐、不排程。

## 職責與邊界

本目標負責：

- 解析子命令與旗標（[clap](../../dependencies/clap.md)），把解析錯誤轉為結束碼 `2`。
- 決定設定檔與 rclone 執行檔位置。
- 在修改設定或執行同步前取得 [file_lock](../tools/file_lock/spec.md)。
- 協調 [config](../config/spec.md) 完成 `add`、`list`、`remove`、`reset`，協調 [rclone](../rclone/spec.md) 與 [runner](../runner/spec.md) 完成 `run`。
- 輸出訊息與結束碼對應；程序入口（`src/main.rs`）讀取環境並安裝訊號處理。

本目標不負責：

- 工作資料驗證規則（`config`）、rclone 參數（`rclone`）、同步安全檢查（`runner`）。

## 使用情境

| 使用者或呼叫端 | 使用時機 | 要完成的結果 |
|---|---|---|
| 使用者 | 管理工作清單 | `add`、`list`、`remove`、`reset` |
| 使用者 | 同步 | `rcjob`、`rcjob run [JOB...]`、`--dry-run` |
| 排程或腳本 | 自動同步 | 依結束碼判斷結果，`list --format json` 讀取清單 |

## 依賴與前置條件

| 依賴或條件 | 用途 | 無法使用時的結果 |
|---|---|---|
| [clap](../../dependencies/clap.md) | 命令列解析 | 編譯期依賴 |
| [serde_json](../../dependencies/serde.md) | `list --format json` | 編譯期依賴 |
| 環境變數 `HOME`、`XDG_CONFIG_HOME`、`RCJOB_CONFIG`、`RCJOB_RCLONE`、`PATH` | 決定位置（`CLI-06`） | 依 `CLI-06` 處理 |
| 官方 rclone 執行檔 | `run` | 結束碼 `3` |

## 引用方式

| 項目 | 內容 |
|---|---|
| 封裝形式 | 命令列程式 `rcjob`；library 模組 `rcjob::cli` |
| 加入方式 | `Cargo.toml` 的套件 binary（`src/main.rs`），`src/lib.rs` 宣告 `pub mod cli;` |
| 引用方式 | 終端機執行 `rcjob <子命令>`；程式內呼叫 `rcjob::cli::run`，範例見 [examples.md](examples.md) |

## 公開介面

### 公開項目摘要

| 名稱 | 類型 | 用途 | 對應規格 | 必要內部流程 |
|---|---|---|---|---|
| `rcjob [-n] [-v] [--force]` | 命令列（無子命令） | 依方向同步全部工作 | `CLI-01` | 無 |
| `rcjob run [-n] [-v] [--force] [JOB...]` | 命令列子命令 | 依方向同步選取的工作（未指定時全部） | `CLI-01` | 無 |
| `rcjob add LOCAL REMOTE --oneway\|--copy\|--twoway [--name NAME] [--conflict MODE] [-- RCLONE_ARGS...]` | 命令列子命令 | 新增工作 | `CLI-02` | 無 |
| `rcjob list [--format text\|json]`（別名 `ls`） | 命令列子命令 | 列出工作 | `CLI-03` | 無 |
| `rcjob remove JOB`（別名 `rm`） | 命令列子命令 | 移除工作 | `CLI-04` | 無 |
| `rcjob reset JOB` | 命令列子命令 | 讓雙向工作下次重建基準 | `CLI-05` | 無 |
| `--config PATH`、`--rclone PATH` | 全域旗標 | 指定設定檔與 rclone 位置 | `CLI-06` | 無 |
| `-h`／`--help`、`-V`／`--version` | 旗標 | 說明與版本 | `CLI-09` | 無 |
| 結束碼 | 命令列契約 | 給腳本判斷結果 | `CLI-08` | 無 |
| `run(args, env, backend, out, err) -> i32` | 公開函式 | 測試與入口共用的執行函式 | `CLI-01`–`CLI-09` | 無 |
| `Env`、`Backend`、`SystemBackend` | 型別、trait | 環境快照與 rclone 建立方式（測試接點） | `CLI-06` | 無 |

### `rcjob [-n] [-v] [--force]`、`rcjob run [-n|--dry-run] [-v|--verbose] [--force] [JOB...]`

未指定子命令時同步全部工作，且不接受 JOB；選取部分工作必須使用 `run`，使工作名稱不會與子命令混淆。

#### 輸入

| 名稱 | 型別 | 必要性 | 預設值 | 限制與說明 |
|---|---|---|---|---|
| `JOB` | 字串，可多個，只用於 `run` | 選填 | 全部工作 | 依 `CFG-06` 選取；重複的工作只執行一次，依第一次出現的順序 |
| `-n`、`--dry-run` | 旗標 | 選填 | 否 | 試跑（`RUN-06`） |
| `-v`、`--verbose` | 旗標 | 選填 | 否 | 傳 `-v` 給 rclone |
| `--force` | 旗標 | 選填 | 否 | 略過單向來源為空的檢查（`RUN-03`） |

### `rcjob add LOCAL REMOTE ...`

#### 輸入

| 名稱 | 型別 | 必要性 | 預設值 | 限制與說明 |
|---|---|---|---|---|
| `LOCAL` | 路徑 | 必要 | 無 | 已存在的本機目錄 |
| `REMOTE` | 字串 | 必要 | 無 | rclone 遠端 |
| `--oneway`、`--copy`、`--twoway` | 旗標 | 必要，三選一 | 無 | 同步方向 |
| `--name` | 字串 | 選填 | 依 `CFG-04` 自動命名 | 工作名稱 |
| `--conflict` | `none`、`newer`、`older`、`larger`、`smaller`、`path1`、`path2` | 選填，只能搭配 `--twoway` | `none` | bisync 衝突處理 |
| `RCLONE_ARGS` | 字串，`--` 之後 | 選填 | 無 | 依 `CFG-08` 檢查後存入 `rclone_args` |

### `rcjob list [--format text|json]`

#### 輸入

| 名稱 | 型別 | 必要性 | 預設值 | 限制與說明 |
|---|---|---|---|---|
| `--format` | `text`、`json` | 選填 | `text` | 輸出格式 |

### `rcjob remove JOB`、`rcjob reset JOB`

#### 輸入

| 名稱 | 型別 | 必要性 | 預設值 | 限制與說明 |
|---|---|---|---|---|
| `JOB` | 字串 | 必要 | 無 | 依 `CFG-06` 選取，恰好一個 |

### `run(args: Vec<OsString>, env: &Env, backend: &mut dyn Backend, out: &mut dyn Write, err: &mut dyn Write) -> i32`

`args` 第一個元素為程式名稱。回傳 `CLI-08` 的結束碼，不呼叫 `process::exit`。

```rust
pub struct Env {
    pub home: Option<PathBuf>,
    pub xdg_config_home: Option<OsString>,
    pub rcjob_config: Option<OsString>,
    pub rcjob_rclone: Option<OsString>,
    pub path: Option<OsString>,
    pub cwd: PathBuf,
}
pub trait Backend {
    fn rclone(&mut self, program: PathBuf) -> Box<dyn Rclone>;
}
```

`Env::from_process()` 讀取目前程序的環境；`SystemBackend` 在第一次建立 rclone 時呼叫 `install_signal_handlers()`（`RCL-07`）並回傳 `SystemRclone`。

## 資料契約

### `rcjob list --format json` 輸出

| 欄位 | 型別 | 必要性 | 限制 | 說明 |
|---|---|---|---|---|
| `config` | 字串 | 必要 | 絕對或使用者指定路徑 | 設定檔位置 |
| `jobs` | 陣列 | 必要 | 依設定順序 | 工作清單 |
| `jobs[].number` | 整數 | 必要 | 從 1 起算 | 可作為 JOB 使用 |
| `jobs[].name`、`mode`、`local`、`remote` | 字串 | 必要 | 同設定檔 | 工作欄位 |
| `jobs[].conflict` | 字串 | 條件式 | 只在 `twoway`，未設定時為 `none` | 衝突處理 |
| `jobs[].initialized` | 布林 | 條件式 | 只在 `twoway` | 是否已建立基準 |
| `jobs[].rclone_args` | 字串陣列 | 必要 | 可為空 | 附加參數 |

輸出為縮排兩格的 JSON，結尾有換行。

## 行為規格

### 公開行為

#### CLI-01：同步（`run`）

行為規則：

- 依 `CLI-06` 載入設定；沒有任何工作時印出 `No jobs yet. Add one with: rcjob add LOCAL REMOTE --oneway|--copy|--twoway` 並以 `0` 結束，不取得鎖、不尋找 rclone。
- 依序：取得鎖（`CLI-07`）→ 重新載入設定 → 依 `CFG-06` 選取工作 → 尋找 rclone 並執行 `version`（`CLI-06`）→ 以 `parse_version` 解析 → 呼叫 `run_jobs`（[runner](../runner/spec.md)）。
- 結果：`Summary.interrupted` 為真 → `130`；有失敗或跳過 → `1`；否則 `0`。
- `-n`、`-v`、`--force` 寫在其他子命令之前（例如 `rcjob -n list`）時，印出 `rcjob: --dry-run, --verbose and --force go after the subcommand, e.g. rcjob run --dry-run JOB` 並以 `2` 結束。
- `--config`、`--rclone` 可寫在子命令之前或之後。

失敗或禁止行為：

- 選取錯誤 → `2`；rclone 找不到或 `version` 失敗 → `3`，此時不執行任何工作。

#### CLI-02：新增工作（`add`）

行為規則（依序檢查，第一個失敗即結束）：

1. 方向旗標恰好一個（解析錯誤，`2`）；`--conflict` 只搭配 `--twoway`，否則印出 `rcjob: --conflict only applies to --twoway jobs` 並以 `2` 結束。
2. `LOCAL` 不可看起來像遠端（`looks_like_remote`），否則印出 `rcjob: LOCAL comes first: <值> looks like a remote` 並以 `2` 結束。
3. `LOCAL` 依 `normalize_local` 正規化後必須是已存在的目錄，否則 `2`。
4. `REMOTE` 經 `clean_remote` 後不可為空，否則 `2`。
5. `RCLONE_ARGS` 符合 `CFG-08`，否則 `2`。
6. 取得鎖（`CLI-07`），載入設定。
7. 指定 `--name` 時依 `validate_name` 檢查，否則以 `unique_name` 自動命名。
8. `Config::add`（`CFG-05`），失敗 `2`；儲存設定（`CFG-03`），失敗 `1`。

輸出與副作用：

- `REMOTE` 不含 `name:` 前綴時，標準錯誤先印出 `warning: <遠端> has no "name:" prefix, so rclone treats it as a local path.`（不阻止新增）。
- 成功時標準輸出印出 `added <名稱>  <模式>  <顯示路徑> -> <遠端>`，接著：
  - `oneway`：`Files in <遠端> that are not in <顯示路徑> will be deleted on each run. Preview with: rcjob run --dry-run <名稱>`
  - `twoway`：`The first run builds a baseline with bisync --resync (the newer copy wins where both sides differ). Preview with: rcjob run --dry-run <名稱>`
  - `copy`：不另外印出。

失敗或禁止行為：

- 不會呼叫 rclone，也不檢查遠端是否存在。

#### CLI-03：列出工作（`list`）

行為規則：

- 不取得鎖、不呼叫 rclone。
- 文字格式：沒有工作時印出 `CLI-01` 的提示；否則印出表頭 `#  NAME  MODE  LOCAL  REMOTE  STATE` 的對齊表格（欄位間至少兩格空白，行尾不留空白），`LOCAL` 使用 `display_path`。`STATE` 欄：`twoway` 為 `ready` 或 `needs resync`，衝突處理不是 `none` 時接 `, conflict=<值>`；有 `rclone_args` 時接 `, args: <以 RCL-04 規則顯示的參數>`（非雙向工作直接以 `args: ...` 開頭）。表格後印出空行與 `config: <設定檔顯示路徑>`。
- JSON 格式依 [資料契約](#rcjob-list---format-json-輸出)，沒有工作時 `jobs` 為空陣列。

#### CLI-04：移除工作（`remove`）

行為規則：

- 取得鎖、載入、依 `CFG-06` 選取、從清單移除、儲存。
- 標準輸出印出 `removed <名稱>  <模式>  <顯示路徑> -> <遠端>` 與 `No files were changed on either side.`；`twoway` 另印出 `bisync state for this pair remains in rclone's cache directory and can be deleted manually.`。

失敗或禁止行為：

- 不呼叫 rclone、不刪除任何同步檔案或 bisync 狀態。

#### CLI-05：重建基準（`reset`）

行為規則：

- 取得鎖、載入、選取；工作必須是 `twoway`，把 `initialized` 設為 `false` 並儲存，印出 `<名稱> will rebuild its baseline with --resync on the next run.`。

失敗或禁止行為：

- 非 `twoway` 工作印出 `rcjob: <名稱> is a <模式> job; reset only applies to twoway jobs.` 並以 `2` 結束，設定不變。

#### CLI-06：設定檔與 rclone 位置

行為規則：

- 設定檔：`--config` → 非空的 `RCJOB_CONFIG` → 非空且為絕對路徑的 `XDG_CONFIG_HOME` 加上 `rcjob/config.json` → `HOME` 加上 `.config/rcjob/config.json`。相對路徑以 `cwd` 為基準。
- rclone：`--rclone` → 非空的 `RCJOB_RCLONE` → 在 `PATH` 中尋找名為 `rclone` 的可執行一般檔案。前兩者的值含 `/` 時直接作為路徑，否則同樣在 `PATH` 中尋找該名稱。

失敗或禁止行為：

- 無法決定設定檔位置時印出 `rcjob: cannot determine the config location; set RCJOB_CONFIG or HOME` 並以 `1` 結束。
- 找不到 rclone 時印出 `rcjob: rclone not found; install it (brew install rclone) or set RCJOB_RCLONE` 並以 `3` 結束；`version` 失敗時印出 `rcjob: <錯誤訊息>` 並以 `3` 結束。

#### CLI-07：單實例鎖

行為規則：

- `run`（有工作時）、`add`、`remove`、`reset` 在讀取要修改的設定前，以非阻塞方式取得 `lock_path(<設定檔>)` 的獨佔鎖，直到命令結束才釋放。
- `list`、`--help`、`--version` 不取得鎖。

失敗或禁止行為：

- 鎖被占用時立即印出 `rcjob: another rcjob is running (lock: <鎖檔路徑>)` 並以 `4` 結束，不等待、不重試。
- 建立或鎖定鎖檔發生 I/O 錯誤時以 `1` 結束。

#### CLI-08：結束碼

| 結束碼 | 意義 |
|---|---|
| `0` | 成功（含沒有工作、試跑成功） |
| `1` | 有工作失敗或被跳過，或其他執行期 I/O 錯誤（儲存設定、鎖檔、無法決定設定檔位置） |
| `2` | 命令列參數或輸入錯誤（含選取不到工作、名稱或參數不合法、重複工作、`reset` 用在非雙向工作） |
| `3` | rclone 無法使用（找不到、無法執行 `rclone version`） |
| `4` | 另一個 rcjob 正在使用同一份設定檔 |
| `5` | 設定檔無法讀取或內容不合法（含由較新版 rcjob 寫入） |
| `130` | 同步過程被 Ctrl-C 或 SIGTERM 中斷 |

- rcjob 自身的錯誤訊息印在標準錯誤，以 `rcjob: ` 開頭；clap 的解析錯誤沿用 clap 的訊息格式。

#### CLI-09：說明與版本

行為規則：

- `-h`、`--help`（含各子命令）在標準輸出印出說明並以 `0` 結束。
- `-V`、`--version` 在標準輸出印出 `rcjob <套件版本>` 並以 `0` 結束。
- 兩者都不讀取設定檔、不取得鎖、不呼叫 rclone。

## 錯誤與失敗行為

| 情境 | 穩定錯誤或結果 | 必要資料 | 副作用與禁止行為 |
|---|---|---|---|
| 解析錯誤 | `2` | clap 訊息 | 不讀設定 |
| 輸入錯誤（`ConfigError::Input`） | `2` | 錯誤說明 | 設定不變 |
| 設定檔錯誤（`ConfigError::Io`、`ConfigError::Format`） | `5` | 路徑與原因 | 不覆寫設定 |
| 儲存設定失敗 | `1` | 原因 | 原設定不變 |
| rclone 無法使用 | `3` | 原因 | 不執行任何工作 |
| 鎖被占用 | `4` | 鎖檔路徑 | 不等待 |

## 實作設計

### 實作位置與執行平台

| 項目 | 內容 |
|---|---|
| 程式位置 | `src/cli/mod.rs`、`src/lib.rs`、`src/main.rs`（單元測試位於 `src/cli/test.rs` 與 `src/main/test.rs`） |
| 執行平台與必要能力 | macOS、Linux |

### 關鍵檔案與模組

| 檔案或模組 | 職責 | 不得處理的內容 |
|---|---|---|
| `src/main.rs` | 以 `Env::from_process()`、`SystemBackend`、標準輸出／錯誤呼叫 `cli::run`，以回傳值結束程序 | 任何命令邏輯 |
| `src/lib.rs` | 宣告公開模組 | 可執行邏輯 |
| `src/cli/mod.rs` | 本規格的全部行為 | 同步安全判斷、rclone 參數 |

### 測試接點

| 要控制的條件 | 接點或替代介面 | 正式環境限制 |
|---|---|---|
| 環境變數與工作目錄 | `Env` 結構，由呼叫端提供 | 正式入口只使用 `Env::from_process()` |
| rclone | `Backend` trait 回傳假 `Rclone` | 正式入口只使用 `SystemBackend` |
| 輸出 | `out`、`err` 參數 | 正式入口使用程序的標準輸出與錯誤 |

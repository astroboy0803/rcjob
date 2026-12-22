# config 規格

## 摘要

定義 rcjob 的同步工作資料模型與設定檔契約：載入、驗證、原子儲存、工作名稱規則、JOB 選取規則，以及本機路徑、遠端與附加 rclone 參數的正規化與檢查。其他模組只透過本模組讀寫工作清單。

## 職責與邊界

本目標負責：

- 設定檔 JSON 格式、版本與欄位驗證。
- 載入（檔案不存在視為空清單）與 `0600` 原子儲存。
- 工作名稱的格式、保留字、自動命名與唯一性。
- 依編號、名稱、本機路徑或遠端選取工作。
- 本機路徑展開與正規化、遠端字串整理、附加 rclone 參數的管理旗標檢查、顯示用路徑縮寫。

本目標不負責：

- 決定設定檔位置（由 [cli](../cli/spec.md#cli-06設定檔與-rclone-位置) 決定）。
- 檔案鎖（由 [file_lock](../tools/file_lock/spec.md) 提供，由 cli 取得）。
- 呼叫 rclone 或判斷同步安全（由 [rclone](../rclone/spec.md) 與 [runner](../runner/spec.md) 負責）。

## 使用情境

| 使用者或呼叫端 | 使用時機 | 要完成的結果 |
|---|---|---|
| cli | `add`、`remove`、`reset`、`list`、`run` | 讀取並修改工作清單、解析使用者給的 JOB |
| runner | 雙向工作初始化成功後 | 把 `initialized` 寫回設定檔 |

## 依賴與前置條件

| 依賴或條件 | 用途 | 無法使用時的結果 |
|---|---|---|
| [serde / serde_json](../../dependencies/serde.md) | JSON 讀寫與未知欄位拒絕 | 編譯期依賴 |
| [atomic_file](../tools/atomic_file/spec.md) `AF-01` | 設定檔原子寫入與 `0600` 權限 | 回傳 I/O 錯誤，原設定檔不變 |

## 引用方式

| 項目 | 內容 |
|---|---|
| 封裝形式 | library 模組 `rcjob::config` |
| 加入方式 | `src/lib.rs` 宣告 `pub mod config;` |
| 引用方式 | `use rcjob::config::{Config, Job, Mode};`，範例見 [examples.md](examples.md) |

## 公開介面

### 公開項目摘要

| 名稱 | 類型 | 用途 | 對應規格 | 必要內部流程 |
|---|---|---|---|---|
| `Mode`、`Conflict`、`Job`、`Config` | 型別 | 工作清單資料模型 | [資料契約](#資料契約) | 無 |
| `Config::load(path)` | 函式 | 載入並驗證設定檔 | `CFG-01`、`CFG-02` | 無 |
| `Config::save(&self, path)` | 方法 | 原子儲存設定檔 | `CFG-03` | 無 |
| `Config::add(&mut self, job)` | 方法 | 加入一個工作並檢查重複 | `CFG-05` | 無 |
| `Config::unique_name(&self, local)` | 方法 | 由本機目錄產生不重複的工作名稱 | `CFG-04` | 無 |
| `Config::select(&self, selector, cwd, home)` | 方法 | 把 JOB 字串解析為工作索引 | `CFG-06` | 無 |
| `validate_name(name)` | 函式 | 檢查使用者指定的名稱 | `CFG-04` | 無 |
| `normalize_local(input, cwd, home)`、`looks_like_remote(s)`、`clean_remote(s)` | 函式 | 路徑與遠端整理 | `CFG-07` | 無 |
| `check_rclone_args(args)` | 函式 | 拒絕由 rcjob 管理的 rclone 旗標 | `CFG-08` | 無 |
| `display_path(path, home)`、`lock_path(config_path)` | 函式 | 顯示用路徑與鎖檔路徑 | `CFG-09` | 無 |
| `ConfigError` | 型別 | 錯誤分類 | [錯誤與失敗行為](#錯誤與失敗行為) | 無 |

### `Config::load(path: &Path) -> Result<Config, ConfigError>`

讀取並驗證設定檔；檔案不存在時回傳 `version = 1`、沒有工作的設定。

對應規格：`CFG-01`、`CFG-02`

#### 輸入

| 名稱 | 型別 | 必要性 | 預設值 | 限制與說明 |
|---|---|---|---|---|
| `path` | `&Path` | 必要 | 無 | 設定檔路徑 |

#### 輸出

| 型別或結果 | 說明 |
|---|---|
| `Config` | 已通過 `CFG-02` 驗證的設定 |

#### 失敗

| 情境 | 穩定錯誤或結果 |
|---|---|
| 讀取失敗（不含檔案不存在） | `ConfigError::Io` |
| JSON 格式、欄位或驗證錯誤、版本較新 | `ConfigError::Format` |

### `Config::save(&self, path: &Path) -> io::Result<()>`

以 `0600` 原子寫入設定檔；父目錄不存在時以 `0700` 建立。

對應規格：`CFG-03`

### `Config::add(&mut self, job: Job) -> Result<(), ConfigError>`

驗證並把工作加到清單最後。

對應規格：`CFG-05`

失敗：名稱不合法、名稱重複、相同本機路徑與遠端的工作已存在 → `ConfigError::Input`。

### `Config::unique_name(&self, local: &Path) -> String`

依 `CFG-04` 的自動命名規則產生不與現有工作重複的名稱。

### `Config::select(&self, selector: &str, cwd: &Path, home: Option<&Path>) -> Result<usize, ConfigError>`

依 `CFG-06` 把使用者輸入的 JOB 轉成 `jobs` 的索引（從 0 起算）。

失敗：找不到、不明確或編號超出範圍 → `ConfigError::Input`。

### `normalize_local(input: &str, cwd: &Path, home: Option<&Path>) -> Result<PathBuf, ConfigError>`

把使用者輸入的本機路徑轉成絕對且正規化的路徑（不解析符號連結、不檢查存在）。

對應規格：`CFG-07`

### `check_rclone_args(args: &[String]) -> Result<(), ConfigError>`

檢查使用者附加的 rclone 參數不含管理旗標。

對應規格：`CFG-08`

## 資料契約

### 設定檔 `config.json`

頂層物件：

| 欄位 | 型別 | 必要性 | 限制 | 說明 |
|---|---|---|---|---|
| `version` | 整數 | 必要 | 目前只接受 `1` | 設定檔格式版本 |
| `jobs` | 陣列 | 必要 | 元素為工作物件，順序即執行與顯示順序 | 同步工作清單 |

工作物件：

| 欄位 | 型別 | 必要性 | 限制 | 說明 |
|---|---|---|---|---|
| `name` | 字串 | 必要 | 符合 `CFG-04` 名稱規則，清單內唯一 | 工作的穩定識別名稱 |
| `local` | 字串 | 必要 | 絕對路徑 | 本機目錄 |
| `remote` | 字串 | 必要 | 非空 | rclone 遠端，例如 `gdrive:Backup/work` |
| `mode` | 字串 | 必要 | `oneway`、`copy`、`twoway` | 同步方向 |
| `conflict` | 字串 | 條件式 | 只允許出現在 `twoway`；`none`、`newer`、`older`、`larger`、`smaller`、`path1`、`path2`；省略視為 `none` | bisync 衝突處理 |
| `initialized` | 布林 | 條件式 | 只允許出現在 `twoway`；省略視為 `false` | bisync 是否已完成第一次 `--resync` |
| `rclone_args` | 字串陣列 | 選填 | 符合 `CFG-08`；省略視為空陣列 | 附加在 rclone 指令後的參數 |

範例：

```json
{
  "version": 1,
  "jobs": [
    { "name": "work", "local": "/Users/me/Documents/work", "remote": "gdrive:Backup/work", "mode": "oneway" },
    { "name": "notes", "local": "/Users/me/Projects/notes", "remote": "gdrive:Shared/notes", "mode": "twoway", "initialized": true }
  ]
}
```

寫出時：`conflict` 為 `none` 時省略、`initialized` 為 `false` 時省略、`rclone_args` 為空時省略；非 `twoway` 工作不寫出 `conflict` 與 `initialized`。檔案內容為縮排兩格的 JSON，結尾有換行。

## 行為規格

### 公開行為

#### CFG-01：載入設定檔

輸入或觸發：

- 呼叫 `Config::load(path)`。

行為規則：

- 檔案不存在時回傳空設定，且不建立任何檔案或目錄。
- 檔案存在時解析 JSON 並依 `CFG-02` 驗證。

失敗或禁止行為：

- 其他讀取錯誤回傳 `ConfigError::Io`，訊息含路徑。

#### CFG-02：設定檔驗證

行為規則：

- 拒絕未知欄位、缺少必要欄位、欄位型別錯誤或列舉值不在允許範圍。
- `version` 大於 `1` 時拒絕，訊息說明此設定檔由較新的 rcjob 寫入；`version` 為 `0` 時同樣拒絕。
- 拒絕：名稱不符 `CFG-04`、名稱重複、`local` 不是絕對路徑、`remote` 為空、相同 `local` 與 `remote` 的工作重複、非 `twoway` 工作帶有 `conflict` 或 `initialized`、`rclone_args` 不符 `CFG-08`。

失敗或禁止行為：

- 一律回傳 `ConfigError::Format`，訊息含路徑與第一個違反的規則；不得以預設值修補或忽略錯誤欄位。

#### CFG-03：原子儲存

行為規則：

- 父目錄不存在時建立，新建的目錄權限為 `0700`；既有目錄權限不變。
- 依 [資料契約](#資料契約) 的寫出規則序列化，透過 `AF-01` 原子寫入，檔案權限 `0600`。

失敗或禁止行為：

- 寫入失敗時回傳 `io::Error`，原設定檔內容不變、不留暫存檔。

#### CFG-04：工作名稱

行為規則：

- 合法名稱：1–64 個字元；第一個字元為英數字；其餘為英數字、`.`、`_`、`-`；不可全為數字（避免與編號混淆）；不可為保留字 `run`、`add`、`list`、`ls`、`remove`、`rm`、`reset`、`help`（比對不分大小寫）。
- 自動命名：取本機目錄的最後一段，把不合法字元換成 `-`，去掉開頭的非英數字元，截至 64 個字元；結果為空、全為數字或為保留字時改用 `job`。名稱已被使用時依序加上 `-2`、`-3`……直到不重複（加上後綴仍須符合 64 字元上限，必要時截短主體）。

失敗或禁止行為：

- `validate_name` 對不合法名稱回傳 `ConfigError::Input`，訊息說明規則。

#### CFG-05：加入工作

行為規則：

- 依序檢查：名稱合法（`CFG-04`）、名稱未被使用、沒有相同 `local` 與 `remote` 的工作、`rclone_args` 符合 `CFG-08`、非 `twoway` 工作沒有 `conflict` 與 `initialized`。全部通過才加到清單最後。
- 允許同一個本機目錄同步到不同遠端。

失敗或禁止行為：

- 任一檢查失敗回傳 `ConfigError::Input`，清單不變。

#### CFG-06：選取工作

行為規則（依序嘗試，第一個命中的規則決定結果）：

1. 全為數字：視為 `rcjob list` 顯示的編號（從 1 起算）；超出範圍時失敗，不再嘗試其他規則。
2. 與某個工作的 `name` 完全相同。
3. 依 `CFG-07` 正規化為本機路徑後，與工作的 `local` 相同；恰好一個時命中，多個時失敗並列出候選名稱。
4. 依 `CFG-07` 整理後與工作的 `remote` 相同；恰好一個時命中，多個時失敗並列出候選名稱。

失敗或禁止行為：

- 都沒有命中、不明確或編號超出範圍時回傳 `ConfigError::Input`，訊息提示可用 `rcjob list` 查看。

#### CFG-07：本機路徑與遠端

行為規則：

- `normalize_local`：`~` 或 `~/` 開頭時以 `home` 展開；相對路徑以 `cwd` 為基準；以字面方式移除 `.`、解析 `..`、移除結尾 `/`；不解析符號連結、不檢查是否存在。
- `looks_like_remote`：字串不以 `/`、`~`、`.` 開頭，且第一個 `/` 之前含有 `:` 時為真（rclone 會把它當成 `遠端:路徑`）。
- `clean_remote`：移除結尾多餘的 `/`，但保留 `name:` 與 `name:/` 的形式。

失敗或禁止行為：

- 輸入為空字串，或以 `~` 開頭但沒有 `home`，回傳 `ConfigError::Input`。

#### CFG-08：附加 rclone 參數限制

行為規則：

- 拒絕下列由 rcjob 管理的旗標，含 `--旗標=值` 形式：`--dry-run`、`-n`、`--interactive`、`-i`、`--resync`、`--resync-mode`、`--conflict-resolve`、`--conflict-loser`、`--conflict-suffix`、`--suffix-keep-extension`。
- 其他參數原樣保留，不檢查是否為合法的 rclone 旗標。

失敗或禁止行為：

- 回傳 `ConfigError::Input`，訊息指出被拒絕的旗標與原因（由 rcjob 管理）。

#### CFG-09：顯示路徑與鎖檔路徑

行為規則：

- `display_path`：路徑等於 `home` 時顯示 `~`，位於 `home` 之下時以 `~/` 取代前綴，其餘原樣顯示。
- `lock_path`：在設定檔路徑後加上 `.lock`，例如 `config.json.lock`。

## 錯誤與失敗行為

| 情境 | 穩定錯誤或結果 | 必要資料 | 副作用與禁止行為 |
|---|---|---|---|
| 設定檔無法讀取 | `ConfigError::Io` | 路徑與系統錯誤 | 不建立或修改檔案 |
| 設定檔內容不合法或版本較新 | `ConfigError::Format` | 路徑與違反的規則 | 不修補、不覆寫 |
| 使用者輸入不合法（名稱、選取、路徑、參數、重複） | `ConfigError::Input` | 說明與可行的修正方式 | 清單不變 |
| 儲存失敗 | `io::Error` | 系統錯誤 | 原檔不變、無暫存檔 |

## 實作設計

### 實作位置與執行平台

| 項目 | 內容 |
|---|---|
| 程式位置 | `src/config/mod.rs`（單元測試位於 `src/config/test.rs`） |
| 執行平台與必要能力 | Rust 2024 edition；macOS、Linux |

### 技術限制與理由

| 限制 | 原因 | 影響的行為或風險 |
|---|---|---|
| 以 `deny_unknown_fields` 反序列化 | 舊版 rcjob 讀到新版欄位時若忽略，下次儲存會靜默丟失資料 | `CFG-02` |
| `local` 以字面正規化、不解析符號連結 | 使用者看到與輸入一致的路徑；外接硬碟未掛載時仍能比對與移除工作 | `CFG-06`、`CFG-07` |

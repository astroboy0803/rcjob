# runner 規格

## 摘要

依序執行使用者選取的同步工作：每個工作先做事前安全檢查，再透過 [rclone](../rclone/spec.md) 執行；負責雙向工作的初始化流程與狀態寫回、衝突檔提示、失敗提示、中斷後停止，以及最後的摘要。

## 職責與邊界

本目標負責：

- 工作執行順序、每個工作的標題與指令顯示。
- 事前檢查：本機目錄存在、單向 `sync` 來源非空、雙向工作的 rclone 版本。
- 雙向工作第一次執行的遠端目錄建立、`--resync`，以及成功後寫回 `initialized`。
- 雙向同步後掃描並列出衝突檔。
- 結束碼 `7` 的重建基準提示、中斷後停止、彙整摘要。

本目標不負責：

- 命令列解析、JOB 選取、鎖、尋找 rclone 與結束碼對應（由 [cli](../cli/spec.md) 負責）。
- rclone 參數內容（由 [rclone](../rclone/spec.md#rcl-01工作參數組裝) 定義）。

## 使用情境

| 使用者或呼叫端 | 使用時機 | 要完成的結果 |
|---|---|---|
| cli | `rcjob`、`rcjob --dry-run`、`rcjob run [JOB...]` | 依序執行選取的工作並取得摘要 |

## 依賴與前置條件

| 依賴或條件 | 用途 | 無法使用時的結果 |
|---|---|---|
| [config](../config/spec.md) | 工作資料、`Config::save`、`display_path` | 儲存失敗依 `RUN-05` 處理 |
| [rclone](../rclone/spec.md) | 參數組裝、執行、版本比較、中斷狀態 | 依 `RUN-08` 處理 |
| 呼叫端已取得設定檔鎖 | 寫回 `initialized` 時不與其他 rcjob 衝突 | 由 cli 保證（`CLI-07`） |

## 引用方式

| 項目 | 內容 |
|---|---|
| 封裝形式 | library 模組 `rcjob::runner` |
| 加入方式 | `src/lib.rs` 宣告 `pub mod runner;` |
| 引用方式 | `rcjob::runner::run_jobs(&mut session, &selected, options)`，範例見 [examples.md](examples.md) |

## 公開介面

### 公開項目摘要

| 名稱 | 類型 | 用途 | 對應規格 | 必要內部流程 |
|---|---|---|---|---|
| `Options` | 型別 | `dry_run`、`verbose`、`force` | `RUN-01`–`RUN-06` | 無 |
| `Session` | 型別 | 執行所需的設定、路徑、rclone、版本與輸出 | `RUN-01` | 無 |
| `run_jobs(session, selected, options)` | 函式 | 依序執行工作並回傳摘要 | `RUN-01`–`RUN-10` | 單一工作流程 |
| `Summary` | 型別 | `ok`、`failed`、`skipped`、`interrupted` | `RUN-10` | 無 |
| `find_conflicts(dir)` | 函式 | 列出目錄下的衝突檔相對路徑 | `RUN-07` | 無 |

### `run_jobs(session: &mut Session, selected: &[usize], options: Options) -> Summary`

依 `selected` 的順序執行 `session.config.jobs` 中的工作。

#### 輸入

| 名稱 | 型別 | 必要性 | 預設值 | 限制與說明 |
|---|---|---|---|---|
| `session.config` | `&mut Config` | 必要 | 無 | 已載入的設定；雙向初始化成功後會被修改並儲存 |
| `session.config_path` | `&Path` | 必要 | 無 | 儲存設定的位置 |
| `session.home` | `Option<&Path>` | 選填 | 無 | 顯示路徑用 |
| `session.rclone` | `&mut dyn Rclone` | 必要 | 無 | 執行介面 |
| `session.version` | `Option<Version>` | 選填 | 無 | `rclone version` 解析結果；`None` 表示無法解析 |
| `session.out`、`session.err` | `&mut dyn Write` | 必要 | 無 | 標準輸出與錯誤 |
| `selected` | `&[usize]` | 必要 | 無 | 工作索引，不重複 |
| `options` | `Options` | 必要 | 全部 `false` | 試跑、`-v`、略過空來源檢查 |

#### 輸出

| 型別或結果 | 說明 |
|---|---|
| `Summary` | 各結果的工作數與是否被中斷 |
| 標準輸出／錯誤 | 依各行為規格的訊息 |

## 行為規格

### 公開行為

#### RUN-01：依序執行與顯示

行為規則：

- `options.dry_run` 時先在標準輸出印出 `DRY RUN: rclone runs with --dry-run; nothing will be changed.`。
- 依 `selected` 順序逐一處理，一次只執行一個 rclone。
- 每個工作先在標準輸出印出空行與 `[<序號>/<總數>] <名稱>  <模式>  <顯示路徑> -> <遠端>`。
- 每次執行 rclone 前在標準輸出印出 `$ ` 加上 `command_line`（`RCL-04`），並先清空 rcjob 的輸出緩衝，使訊息順序與 rclone 輸出一致。
- 一個工作失敗或被跳過不影響後續工作。

#### RUN-02：本機目錄必須存在

行為規則：

- 本機目錄不存在或不是目錄時，該工作失敗，標準錯誤印出 `FAILED: local directory <路徑> does not exist; rclone was not run.`，不呼叫 rclone。

#### RUN-03：單向同步來源為空時跳過

適用條件：

- 模式為 `oneway`，且 `options.force` 為 `false`。

行為規則：

- 本機目錄沒有任何項目（`.DS_Store` 不計）時跳過該工作，標準錯誤印出 `SKIPPED: <路徑> is empty, and a oneway sync would delete everything in <遠端>. Run again with --force if that is intended.`，不呼叫 rclone。
- `copy` 與 `twoway` 不做此檢查。

#### RUN-04：雙向同步的 rclone 版本

適用條件：

- 模式為 `twoway`。

行為規則：

- `session.version` 低於 `MIN_BISYNC` 時該工作失敗，標準錯誤印出 `FAILED: twoway jobs need rclone v1.66 or later (found v<版本>).`，不呼叫 rclone。
- `session.version` 為 `None` 時標準錯誤印出 `warning: could not read the rclone version; twoway jobs need v1.66 or later.` 後照常執行。

#### RUN-05：雙向工作初始化

適用條件：

- 模式為 `twoway`、`initialized` 為 `false`、非試跑。

行為規則：

- 先執行 `mkdir_args(remote)`（`RCL-02`）；失敗時該工作失敗且不執行 bisync，標準錯誤依情況印出 `FAILED: could not create <遠端> (rclone exited with code <碼>).`、`FAILED: could not create <遠端> (rclone was terminated by a signal).` 或無法啟動時的 `FAILED: <錯誤訊息>`。
- 再執行 `build_args`（含 `--resync --resync-mode newer`）。
- bisync 成功後把該工作的 `initialized` 設為 `true` 並儲存設定，標準輸出印出 `Baseline created; later runs of <名稱> sync changes in both directions.`。

失敗或禁止行為：

- 儲存失敗時該工作計為失敗，標準錯誤印出 `FAILED: sync succeeded but saving <設定檔> failed: <原因>; the next run will use --resync again.`。
- bisync 失敗時不修改 `initialized`。

#### RUN-06：試跑不改變狀態

適用條件：

- `options.dry_run` 為 `true`。

行為規則：

- 每個 rclone 呼叫都帶 `--dry-run`（`RCL-01`）。
- 不執行 `mkdir`、不修改或儲存設定、不掃描衝突檔。
- 尚未初始化的雙向工作仍帶 `--resync --resync-mode newer`，讓使用者預覽第一次同步。

#### RUN-07：衝突檔提示

適用條件：

- 模式為 `twoway`、非試跑、bisync 結束碼為 0。

行為規則：

- 遞迴掃描本機目錄（不進入符號連結目錄、略過無法讀取的項目），找出檔名以 `.conflict` 加上一個以上數字結尾的檔案，依相對路徑排序。
- 有衝突檔時在標準錯誤印出 `CONFLICTS: <數量> file(s) in <顯示路徑> were changed on both sides; both copies were kept:`，接著每行兩格縮排列出相對路徑，最多 20 筆，超過時加一行 `  ... and <剩餘數量> more`，最後一行 `Keep the copy you want under the original name and delete the other; the next run syncs your choice.`。
- 衝突檔不影響該工作的成功結果。

#### RUN-08：rclone 失敗

行為規則：

- rclone 結束碼非 0：該工作失敗，標準錯誤印出 `FAILED: rclone exited with code <碼>.`。
- rclone 被訊號終止：該工作失敗，標準錯誤印出 `FAILED: rclone was terminated by a signal.`。
- 無法啟動 rclone：該工作失敗，標準錯誤印出 `FAILED: <錯誤訊息>`。
- 雙向工作的 bisync 結束碼為 `7` 時，另印出 `hint: bisync needs a fresh baseline. Check both sides, then run: rcjob reset <名稱> && rcjob run --dry-run <名稱>`。

#### RUN-09：中斷後停止

行為規則：

- 每個工作開始前與結束後檢查 `rclone.interrupted()`；已中斷時不再開始新的工作，尚未開始的工作計為跳過，`Summary.interrupted` 為 `true`。
- 執行中的工作依其 rclone 結果計為成功或失敗。

#### RUN-10：摘要

行為規則：

- 最後在標準輸出印出空行與 `Done: <成功> ok, <失敗> failed, <跳過> skipped`；試跑時接 ` (dry run)`，中斷時接 ` (interrupted)`。

輸出與副作用：

- 回傳 `Summary`；每個選取的工作恰好計入成功、失敗、跳過其中之一。

## 錯誤與失敗行為

| 情境 | 穩定錯誤或結果 | 必要資料 | 副作用與禁止行為 |
|---|---|---|---|
| 本機目錄不存在 | 失敗，`RUN-02` | 路徑 | 不呼叫 rclone |
| 單向來源為空 | 跳過，`RUN-03` | 路徑與遠端 | 不呼叫 rclone |
| rclone 過舊 | 失敗，`RUN-04` | 版本 | 不呼叫 rclone |
| 遠端目錄建立失敗 | 失敗，`RUN-05` | 結束碼 | 不執行 bisync，不修改狀態 |
| 狀態儲存失敗 | 失敗，`RUN-05` | 原因 | 下次重新 `--resync` |
| rclone 失敗 | 失敗，`RUN-08` | 結束碼 | 不修改狀態 |

## 實作設計

### 實作位置與執行平台

| 項目 | 內容 |
|---|---|
| 程式位置 | `src/runner/mod.rs`（單元測試位於 `src/runner/test.rs`） |
| 執行平台與必要能力 | macOS、Linux |

### 必要內部流程與設計約束

#### 單一工作流程

使用於公開入口：

- `run_jobs`

落實規格：

- `RUN-02`–`RUN-08`

必須固定的理由：

- 檢查順序決定是否可能在不安全的狀態下呼叫 rclone；初始化狀態只能在 bisync 成功後寫回，否則下次會漏掉必要的 `--resync`。流程圖見 [diagrams.md](diagrams.md)。

```text
本機目錄不存在 → 失敗
oneway 且來源為空且未 --force → 跳過
twoway 且版本過舊 → 失敗
twoway 且未初始化且非試跑 → rclone mkdir，失敗則結束此工作
顯示並執行 rclone
結束碼 0：
  twoway 且非試跑：未初始化則寫回 initialized；掃描衝突檔
  成功
否則：失敗；twoway 且結束碼 7 時提示 reset
```

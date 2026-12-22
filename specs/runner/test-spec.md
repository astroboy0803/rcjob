# runner 測試規格

## 驗收原則

- 遵循 [SDD 規範](../../standards/sdd/standard.md) 與 [專案測試要求](../../standards/project/testing.md)。
- 全部為預設單元測試：以記錄呼叫的假 `Rclone` 取代 rclone，本機目錄與設定檔都在暫存目錄，輸出寫入記憶體緩衝。
- 假 `Rclone` 可依子命令指定結束碼、在被呼叫時執行指定動作（例如建立衝突檔、改變中斷狀態），並記錄每次呼叫的參數。

## 測試範圍：執行順序與安全檢查

### RUN-T01：依序執行並顯示標題、指令與摘要

對應規格：[spec.md](spec.md) `RUN-01`、`RUN-10`

測試目標：

確認順序、輸出格式與每個工作只計入一種結果。

#### Given

- 三個非空本機目錄的工作：`oneway`、`copy`、已初始化 `twoway`；選取順序為 3、1、2。

#### When

- 呼叫 `run_jobs`。

#### Then

- rclone 依 `bisync`、`sync`、`copy` 順序被呼叫；標準輸出依序有 `[1/3] ...`、`$ rclone bisync ...` 等行，最後為 `Done: 3 ok, 0 failed, 0 skipped`；`Summary` 為 3／0／0、未中斷。

### RUN-T02：本機目錄不存在時失敗且不呼叫 rclone

對應規格：[spec.md](spec.md) `RUN-02`

測試目標：

防止外接硬碟未接上時清空遠端。

#### Given

- 本機目錄不存在的 `oneway` 工作，與一個本機路徑是一般檔案的 `copy` 工作。

#### When

- 呼叫 `run_jobs`。

#### Then

- 兩者皆失敗並印出 `FAILED: local directory ... does not exist; rclone was not run.`；rclone 未被呼叫。

### RUN-T03：單向來源為空時跳過，`--force` 才執行

對應規格：[spec.md](spec.md) `RUN-03`

測試目標：

確認空來源保護只套用在 `oneway`，且 `.DS_Store` 不計。

#### Given

- 只含 `.DS_Store` 的目錄，分別設為 `oneway`、`copy`、`twoway`（已初始化）工作。

#### When

- 先以預設選項、再以 `force = true` 呼叫 `run_jobs`。

#### Then

- 第一次 `oneway` 被跳過並印出 `SKIPPED: ... Run again with --force if that is intended.`，`copy` 與 `twoway` 照常執行；第二次三者都執行。

### RUN-T04：雙向工作需要最低 rclone 版本

對應規格：[spec.md](spec.md) `RUN-04`

測試目標：

確認版本過舊時不呼叫 rclone、無法解析時警告後執行。

#### Given

- 已初始化的 `twoway` 工作與一個 `copy` 工作。

#### When

- 以版本 `1.65.0`、再以 `None` 呼叫 `run_jobs`。

#### Then

- `1.65.0`：`twoway` 失敗並印出 `FAILED: twoway jobs need rclone v1.66 or later (found v1.65.0).`，只有 `copy` 呼叫 rclone；`None`：印出警告，兩者都執行。

## 測試範圍：雙向狀態

### RUN-T05：雙向第一次執行建立遠端、帶 `--resync` 並寫回狀態

對應規格：[spec.md](spec.md) `RUN-05`

測試目標：

確認初始化流程與狀態只在成功後寫回。

#### Given

- 未初始化的 `twoway` 工作，設定檔位於暫存目錄。

#### When

- 連續呼叫 `run_jobs` 兩次。

#### Then

- 第一次依序呼叫 `mkdir <遠端>` 與帶 `--resync --resync-mode newer` 的 bisync，印出 `Baseline created; ...`，設定檔中 `initialized` 為 `true`；第二次只呼叫不帶 `--resync` 的 bisync。

### RUN-T06：初始化各步驟失敗時不寫回狀態

對應規格：[spec.md](spec.md) `RUN-05`

測試目標：

確認 `mkdir` 失敗、bisync 失敗與儲存失敗的處理。

#### Given

- 未初始化的 `twoway` 工作；分別讓 `mkdir` 回傳 1、被訊號終止、無法啟動，bisync 回傳 2，以及設定檔路徑的父目錄為一般檔案（儲存必定失敗）。

#### When

- 分別呼叫 `run_jobs`。

#### Then

- `mkdir` 失敗：依情況印出 `FAILED: could not create ... (rclone exited with code 1).`、`... (rclone was terminated by a signal).` 或 `FAILED: <錯誤訊息>`，未呼叫 bisync；bisync 失敗：`initialized` 仍為 `false`；儲存失敗：工作計為失敗並印出 `FAILED: sync succeeded but saving ...`。

### RUN-T07：試跑不改變狀態

對應規格：[spec.md](spec.md) `RUN-06`

測試目標：

確認試跑只傳 `--dry-run`，不建立遠端、不寫設定、不掃描衝突檔。

#### Given

- 未初始化的 `twoway` 工作（本機目錄已有衝突檔）與一個 `oneway` 工作。

#### When

- 以 `dry_run = true` 呼叫 `run_jobs`。

#### Then

- 先印出 `DRY RUN: ...`；所有呼叫都帶 `--dry-run`；沒有 `mkdir`；bisync 帶 `--resync`；設定檔未被建立或修改；沒有 `CONFLICTS` 輸出；摘要結尾為 ` (dry run)`。

## 測試範圍：衝突、失敗與中斷

### RUN-T08：雙向同步後列出衝突檔

對應規格：[spec.md](spec.md) `RUN-07`

測試目標：

確認衝突檔偵測規則、排序、上限與不影響成功結果。

#### Given

- 已初始化 `twoway` 工作；假 rclone 在 bisync 時於本機目錄建立 `a/notes.md.conflict1`、`notes.md.conflict2`、22 個 `f<n>.txt.conflict1`，以及不應列入的 `x.conflict`、`y.conflictA`、`z.conflict1.bak`；另有指向含衝突檔目錄的符號連結。

#### When

- 呼叫 `run_jobs`；另以只含少量衝突檔的目錄直接呼叫 `find_conflicts`。

#### Then

- 標準錯誤印出 `CONFLICTS: 24 file(s) ...`、依相對路徑排序的前 20 筆、`  ... and 4 more` 與處理說明；工作計為成功；`find_conflicts` 不包含不符規則的檔案與符號連結內的檔案。

### RUN-T09：rclone 失敗的回報與重建基準提示

對應規格：[spec.md](spec.md) `RUN-08`

測試目標：

確認各種失敗訊息，以及只有雙向結束碼 7 才提示 reset。

#### Given

- `oneway` 工作 rclone 回傳 7、`twoway` 工作 rclone 回傳 7、`copy` 工作 rclone 被訊號終止、另一個工作 rclone 無法啟動。

#### When

- 呼叫 `run_jobs`。

#### Then

- 分別印出 `FAILED: rclone exited with code 7.`（不提示 reset）、同訊息加上 `hint: ... rcjob reset <名稱> && rcjob run --dry-run <名稱>`、`FAILED: rclone was terminated by a signal.`、`FAILED: <錯誤訊息>`；全部計為失敗。

### RUN-T10：中斷後不再開始新的工作

對應規格：[spec.md](spec.md) `RUN-09`、`RUN-10`

測試目標：

確認中斷時目前工作依結果計算、其餘計為跳過。

#### Given

- 三個工作；假 rclone 在第一次呼叫時把中斷狀態設為真並回傳 0。

#### When

- 呼叫 `run_jobs`。

#### Then

- 只呼叫一次 rclone；`Summary` 為 1／0／2 且 `interrupted` 為真；摘要結尾為 ` (interrupted)`。

## 測試實作

### 共用測試前後處理

#### 假 rclone 與暫存工作區

適用案例：

- RUN-T01–RUN-T10

執行時機：

- 每個案例開始前。

測試前準備（Setup）：

- 建立唯一暫存目錄、本機同步目錄與設定檔路徑；建立假 `Rclone`（程式路徑 `/fake/rclone`）。

測試後處理（Teardown）：

- 刪除暫存目錄。

### 案例追溯

| 案例 ID | 測試檔案與名稱 | 測試類型 | 執行類別 | 前置資料與失敗控制 | 實際呼叫 | 結果與副作用檢查 | 測試後清理 |
|---|---|---|---|---|---|---|---|
| RUN-T01 | `src/runner/test.rs`／`runner::test::runs_selected_jobs_in_order_with_headers_and_summary` | 單元 | 預設 | 三個非空目錄 | `run_jobs` | 呼叫順序、輸出行、`Summary` | 刪除暫存目錄 |
| RUN-T02 | `src/runner/test.rs`／`runner::test::missing_local_directory_fails_without_calling_rclone` | 單元 | 預設 | 不存在路徑與一般檔案 | `run_jobs` | 錯誤訊息、零呼叫 | 刪除暫存目錄 |
| RUN-T03 | `src/runner/test.rs`／`runner::test::empty_oneway_source_is_skipped_unless_forced` | 單元 | 預設 | 只含 `.DS_Store` 的目錄 | `run_jobs` 兩次 | 跳過訊息、呼叫清單 | 刪除暫存目錄 |
| RUN-T04 | `src/runner/test.rs`／`runner::test::twoway_requires_minimum_rclone_version` | 單元 | 預設 | 版本 `1.65.0`、`None` | `run_jobs` 兩次 | 錯誤或警告訊息、呼叫清單 | 刪除暫存目錄 |
| RUN-T05 | `src/runner/test.rs`／`runner::test::twoway_first_run_creates_remote_resyncs_and_saves_state` | 單元 | 預設 | 未初始化工作 | `run_jobs` 兩次 | 參數、輸出、設定檔內容 | 刪除暫存目錄 |
| RUN-T06 | `src/runner/test.rs`／`runner::test::twoway_init_failures_leave_state_unchanged` | 單元 | 預設 | 指定結束碼、無法寫入的設定路徑 | `run_jobs` | 錯誤訊息、`initialized`、呼叫清單 | 刪除暫存目錄 |
| RUN-T07 | `src/runner/test.rs`／`runner::test::dry_run_adds_flag_and_changes_no_state` | 單元 | 預設 | 未初始化工作、既有衝突檔 | `run_jobs` | 參數、設定檔不存在、無衝突輸出 | 刪除暫存目錄 |
| RUN-T08 | `src/runner/test.rs`／`runner::test::conflict_files_are_listed_after_twoway_sync`、`runner::test::find_conflicts_matches_numbered_suffix_only` | 單元 | 預設 | 假 rclone 建立衝突檔、符號連結 | `run_jobs`、`find_conflicts` | 輸出內容、排序、上限 | 刪除暫存目錄 |
| RUN-T09 | `src/runner/test.rs`／`runner::test::rclone_failures_are_reported_with_resync_hint_on_code_7` | 單元 | 預設 | 指定結束碼、`None`、啟動錯誤 | `run_jobs` | 錯誤訊息與提示 | 刪除暫存目錄 |
| RUN-T10 | `src/runner/test.rs`／`runner::test::interrupt_stops_before_next_job` | 單元 | 預設 | 第一次呼叫後設為中斷 | `run_jobs` | 呼叫次數、`Summary`、摘要 | 刪除暫存目錄 |

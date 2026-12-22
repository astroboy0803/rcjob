# 端到端流程 測試規格

## 驗收原則

- 遵循 [SDD 規範](../../../standards/sdd/standard.md) 與 [專案測試要求](../../../standards/project/testing.md)。
- 預設案例執行真正編譯出的 `rcjob` binary，以 `RCJOB_CONFIG` 指向暫存設定檔、`RCJOB_RCLONE` 指向 `tests/fixtures/fake-rclone`，不連網、不呼叫真實 rclone。
- 顯式案例需要真實 rclone，標示 `#[ignore]`，依[顯式執行條件](#顯式執行條件)取得授權後執行。

## 測試範圍：離線端到端

### WF-T01：新增、試跑、同步、衝突、失敗、重建與移除的完整流程

對應規格：[cli/spec.md](../../cli/spec.md) `CLI-01`–`CLI-05`、`CLI-08`，[runner/spec.md](../../runner/spec.md) `RUN-01`、`RUN-05`–`RUN-08`，[rclone/spec.md](../../rclone/spec.md) `RCL-01`、`RCL-06`

測試目標：

以真正的 binary 與子程序串起所有模組，確認 rclone 收到的 argv 與使用者可見結果。

#### Given

- 暫存目錄中含空格的本機目錄 `my work`（有檔案）與 `notes`（有檔案）；假 rclone 記錄每次呼叫的參數。

#### When

- 依序執行：`add <my work> "fake:Backup/my work" --oneway`、`add <notes> fake:notes --twoway`、`list`、`--dry-run`、`rcjob`、`rcjob`（假 rclone 在 bisync 時建立 `notes.md.conflict1`）、讓 bisync 回傳 7 後執行 `rcjob`、`reset notes`、`remove notes`、`list --format json`。

#### Then

- 試跑的每個呼叫帶 `--dry-run`、沒有 `mkdir`；第一次正式同步依序為 `sync`、`mkdir fake:notes`、帶 `--resync` 的 bisync；第二次 bisync 不帶 `--resync` 並在標準錯誤列出 `notes.md.conflict1`；bisync 回傳 7 時結束碼 `1` 並提示 `rcjob reset notes`；含空格的路徑在 argv 中為單一參數；最後的 JSON 只剩 `my-work`。

### WF-T02：SIGTERM 轉送給 rclone 並停止其餘工作

對應規格：[rclone/spec.md](../../rclone/spec.md) `RCL-07`，[runner/spec.md](../../runner/spec.md) `RUN-09`，[cli/spec.md](../../cli/spec.md) `CLI-08`

測試目標：

確認程序層級的中斷行為：rclone 收到 SIGTERM 收尾、rcjob 不再啟動下一個工作並以 130 結束。

#### Given

- 兩個工作；假 rclone 啟動後寫入「已開始」標記並等待，收到 `SIGTERM` 時記錄 `TERM` 後結束。

#### When

- 啟動 `rcjob`，等到標記出現後對 rcjob 程序送出 `SIGTERM`。

#### Then

- 假 rclone 記錄到 `TERM`；只執行了一次 rclone；rcjob 以 `130` 結束，摘要含 ` (interrupted)`。

## 測試範圍：真實 rclone（顯式）

### WF-T03：真實 rclone 的本機路徑三種方向

對應規格：[rclone 查證文件](../../../dependencies/rclone.md)、[runner/spec.md](../../runner/spec.md) `RUN-05`、`RUN-07`，[plan.md](../../../plans/rcjob/plan.md#交付分期與階段順序) P3

測試目標：

以真實 rclone 確認 rcjob 組出的參數被 rclone 接受，且三種方向、初始化與衝突提示符合預期；以本機目錄作為「遠端」，不連網。

#### Given

- 已安裝 rclone v1.66 以上；暫存目錄中的來源與目的目錄。

#### When

- 新增 `oneway`、`copy`、`twoway` 工作並執行 `--dry-run` 與正式同步；在兩邊修改同一個檔案後再次同步。

#### Then

- `oneway` 刪除目的地多出的檔案、`copy` 不刪除、`twoway` 雙向傳遞變更；試跑沒有任何變更；衝突後兩邊都有 `.conflict1`／`.conflict2` 並被列出。

### WF-T04：真實雲端遠端的雙向初始化

對應規格：[runner/spec.md](../../runner/spec.md) `RUN-05`、`RUN-06`，[plan.md](../../../plans/rcjob/plan.md#交付分期與階段順序) P3

測試目標：

確認對真實雲端遠端（例如 Google Drive）建立遠端目錄、`--resync` 與後續同步可用。

#### Given

- 環境變數 `RCJOB_E2E_REMOTE` 指向專供測試、可被清空的遠端目錄（例如 `gdrive:rcjob-e2e`）；rclone 已完成該遠端的授權。

#### When

- 新增 `twoway` 工作，執行 `--dry-run`、正式同步、在本機新增檔案後再同步。

#### Then

- 遠端目錄被建立，檔案出現在遠端；結束後以 `rclone purge` 刪除測試目錄。

## 測試實作

### 共用測試前後處理

#### 暫存工作區與假 rclone

適用案例：

- WF-T01、WF-T02

執行時機：

- 每個案例開始前。

測試前準備（Setup）：

- 建立唯一暫存目錄；設定 `RCJOB_CONFIG`、`RCJOB_RCLONE`、`FAKE_RCLONE_LOG` 與案例所需的 `FAKE_RCLONE_*` 環境變數於子程序，不修改測試程序本身的環境。

測試後處理（Teardown）：

- 刪除暫存目錄。

### 顯式執行條件

| 測試名稱 | 需要的資源 | 成本 | 執行時機與授權 |
|---|---|---|---|
| `real_rclone_local_paths_cover_all_modes` | 本機已安裝 rclone v1.66 以上 | 數秒，不連網 | 升級 rclone 或修改 rclone 參數後；需使用者授權執行真實 rclone |
| `real_cloud_remote_twoway_round_trip` | rclone、已授權的雲端遠端、`RCJOB_E2E_REMOTE` 測試目錄 | 數十秒、少量雲端流量 | 發布前；需使用者授權連線真實雲端並刪除測試目錄 |

### 案例追溯

| 案例 ID | 測試檔案與名稱 | 測試類型 | 執行類別 | 前置資料與失敗控制 | 實際呼叫 | 結果與副作用檢查 | 測試後清理 |
|---|---|---|---|---|---|---|---|
| WF-T01 | `tests/e2e_offline.rs`／`offline_flow_covers_add_sync_conflict_failure_reset_and_remove` | 整合 | 預設 | 假 rclone、`FAKE_RCLONE_EXIT_BISYNC`、`FAKE_RCLONE_CONFLICT` | `rcjob` binary | argv 紀錄、輸出、結束碼、JSON | 刪除暫存目錄 |
| WF-T02 | `tests/e2e_offline.rs`／`sigterm_is_forwarded_and_remaining_jobs_are_skipped` | 整合 | 預設 | 假 rclone `FAKE_RCLONE_WAIT` | `rcjob` binary、`kill -TERM` | `TERM` 紀錄、呼叫次數、結束碼 130 | 刪除暫存目錄 |
| WF-T03 | `tests/e2e_real_rclone.rs`／`real_rclone_local_paths_cover_all_modes` | 整合 | 顯式 | 真實 rclone、暫存目錄 | `rcjob` binary | 兩邊檔案內容、衝突檔 | 刪除暫存目錄 |
| WF-T04 | `tests/e2e_real_rclone.rs`／`real_cloud_remote_twoway_round_trip` | 整合 | 顯式 | 真實 rclone、`RCJOB_E2E_REMOTE` | `rcjob` binary、`rclone lsf`、`rclone purge` | 遠端檔案清單 | `rclone purge` 測試目錄、刪除暫存目錄 |

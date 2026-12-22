# rclone 測試規格

## 驗收原則

- 遵循 [SDD 規範](../../standards/sdd/standard.md) 與 [專案測試要求](../../standards/project/testing.md)。
- 預設測試不呼叫真實 rclone；需要子程序的案例使用暫存目錄中的假 rclone shell 程式。
- 會啟動子程序或觸發訊號的案例以同一把測試互斥鎖序列化，避免平行測試之間互相轉送訊號。

## 測試範圍：參數與版本

### RCL-T01：各模式的參數組裝

對應規格：[spec.md](spec.md) `RCL-01`

測試目標：

確認每種模式的子命令、管理旗標與順序。

#### Given

- `oneway`、`copy`、未初始化 `twoway`（預設衝突）、已初始化 `twoway`（`conflict = newer`）四個工作，本機路徑含空格；其中一個帶 `rclone_args = ["--exclude", "*.tmp"]`。

#### When

- 以 `Flags { dry_run, verbose }` 的各種組合呼叫 `build_args`。

#### Then

- 參數與 `RCL-01` 完全一致；含空格的路徑為單一參數；`rclone_args` 位於管理旗標之後、`--dry-run` 與 `-v` 之前。

### RCL-T02：遠端目錄建立參數

對應規格：[spec.md](spec.md) `RCL-02`

測試目標：

確認 `mkdir` 參數。

#### Given

- 遠端 `gdrive:Shared/my notes`。

#### When

- 呼叫 `mkdir_args`。

#### Then

- 得到 `["mkdir", "gdrive:Shared/my notes"]`。

### RCL-T03：版本解析與比較

對應規格：[spec.md](spec.md) `RCL-03`

測試目標：

確認常見格式與最低版本比較。

#### Given

- `rclone v1.76.1\n- os/version: ...`、`rclone v1.66.0-beta.7890`、`rclone v1.65`、`rclone v2.0.0`、`no version here`、空字串。

#### When

- 呼叫 `parse_version` 並與 `MIN_BISYNC` 比較。

#### Then

- 前四者解析為 (1,76,1)、(1,66,0)、(1,65,0)、(2,0,0)，其中只有 (1,65,0) 低於 `MIN_BISYNC`；後兩者回傳 `None`；`Version` 顯示為 `1.76.1`。

### RCL-T04：指令顯示

對應規格：[spec.md](spec.md) `RCL-04`

測試目標：

確認只在需要時加引號且結果可貼上 shell。

#### Given

- 程式 `/opt/homebrew/bin/rclone`，參數 `sync`、`/a/my docs`、`gdrive:Backup/work`、`it's`、空字串、`--bwlimit=1M`、`*.tmp`。

#### When

- 呼叫 `command_line`。

#### Then

- 得到 `rclone sync '/a/my docs' gdrive:Backup/work 'it'\''s' '' --bwlimit=1M '*.tmp'`。

## 測試範圍：子程序與訊號

### RCL-T05：取得版本

對應規格：[spec.md](spec.md) `RCL-05`

測試目標：

確認成功、結束碼非 0 與無法啟動的結果。

#### Given

- 輸出 `rclone v1.76.1` 的假程式、結束碼 1 的假程式、不存在的路徑。

#### When

- 呼叫 `SystemRclone::version`。

#### Then

- 第一個回傳輸出文字；後兩者回傳 `RcloneError::Spawn`，訊息含程式路徑。

### RCL-T06：執行 rclone

對應規格：[spec.md](spec.md) `RCL-06`

測試目標：

確認參數原樣傳遞、結束碼與失敗回報。

#### Given

- 把每個參數逐行寫入檔案、並以指定結束碼結束的假程式；會以 `kill -KILL $$` 終止自己的假程式；不存在的路徑。

#### When

- 以含空格、引號與 `$HOME` 字樣的參數呼叫 `run`。

#### Then

- 檔案中的參數與輸入完全相同（未被 shell 展開）；回傳 `Some(結束碼)`；被訊號終止時回傳 `None`；不存在時回傳 `RcloneError::Spawn`；`program()` 回傳建立時的路徑。

### RCL-T07：中斷記錄與 SIGTERM 轉送

對應規格：[spec.md](spec.md) `RCL-07`

測試目標：

確認訊號只被記錄、SIGTERM 轉送給執行中的 rclone。

#### Given

- 已呼叫 `install_signal_handlers()`；一個收到 `SIGTERM` 時寫入標記檔並以 3 結束、否則持續等待的假程式。

#### When

- 假程式啟動後對測試程序送出 `SIGTERM`；之後再送出 `SIGINT`。

#### Then

- 測試程序未結束；`run` 回傳 `Some(3)` 且標記檔存在；`interrupted()` 回傳 `true`。

## 測試實作

### 共用測試前後處理

#### 假 rclone 程式

適用案例：

- RCL-T05、RCL-T06、RCL-T07

執行時機：

- 每個案例開始前。

測試前準備（Setup）：

- 取得子程序測試互斥鎖；在唯一暫存目錄寫入 `#!/bin/sh` 假程式並設為可執行。

測試後處理（Teardown）：

- 刪除暫存目錄，釋放互斥鎖。

### 案例追溯

| 案例 ID | 測試檔案與名稱 | 測試類型 | 執行類別 | 前置資料與失敗控制 | 實際呼叫 | 結果與副作用檢查 | 測試後清理 |
|---|---|---|---|---|---|---|---|
| RCL-T01 | `src/rclone/test.rs`／`rclone::test::build_args_for_each_mode`、`rclone::test::build_args_appends_extra_args_then_run_flags` | 單元 | 預設 | 合成工作 | `build_args` | 完整參數陣列 | 無 |
| RCL-T02 | `src/rclone/test.rs`／`rclone::test::mkdir_args_keeps_remote_as_one_argument` | 單元 | 預設 | 遠端字串 | `mkdir_args` | 參數陣列 | 無 |
| RCL-T03 | `src/rclone/test.rs`／`rclone::test::parse_version_accepts_common_formats` | 單元 | 預設 | 版本文字 | `parse_version`、比較 | 解析結果、比較、顯示 | 無 |
| RCL-T04 | `src/rclone/test.rs`／`rclone::test::command_line_quotes_only_when_needed` | 單元 | 預設 | 參數 | `command_line` | 字串結果 | 無 |
| RCL-T05 | `src/rclone/test.rs`／`rclone::test::system_rclone_reports_version_and_failures` | 單元 | 預設 | 假程式、不存在路徑 | `SystemRclone::version` | 輸出或 `Spawn` | 刪除暫存目錄 |
| RCL-T06 | `src/rclone/test.rs`／`rclone::test::system_rclone_runs_with_exact_argv_and_reports_exit` | 單元 | 預設 | 記錄參數的假程式 | `SystemRclone::run` | 參數檔、結束碼、`None`、`Spawn` | 刪除暫存目錄 |
| RCL-T07 | `src/rclone/test.rs`／`rclone::test::sigterm_is_recorded_and_forwarded_to_running_child` | 單元 | 預設 | 等待訊號的假程式、`libc::raise` | `install_signal_handlers`、`run`、`interrupted` | 標記檔、結束碼、中斷狀態 | 刪除暫存目錄 |

# config 測試規格

## 驗收原則

- 遵循 [SDD 規範](../../standards/sdd/standard.md) 與 [專案測試要求](../../standards/project/testing.md)。
- 全部為預設單元測試，只使用暫存目錄與合成設定，不讀寫使用者的 `~/.config/rcjob/`。

## 測試範圍：載入、驗證與儲存

### CFG-T01：設定檔不存在時回傳空清單且不建立檔案

對應規格：[spec.md](spec.md) `CFG-01`

測試目標：

確認首次使用不需要預先建立設定檔，且只讀操作沒有副作用。

#### Given

- 暫存目錄中不存在的設定檔路徑（含不存在的父目錄）。

#### When

- 呼叫 `Config::load`。

#### Then

- 回傳 `version = 1`、`jobs` 為空；父目錄與檔案都沒有被建立。

### CFG-T02：儲存後可讀回，格式與權限符合契約

對應規格：[spec.md](spec.md) `CFG-03`、[資料契約](spec.md#資料契約)

測試目標：

確認寫出規則、權限與往返一致。

#### Given

- 含 `oneway`（有 `rclone_args`）、`copy`、`twoway`（`conflict = newer`、`initialized = true`）與 `twoway`（預設值）的設定；目標父目錄不存在。

#### When

- 呼叫 `save` 後再 `load`。

#### Then

- 讀回內容相同；檔案權限 `0600`、新建目錄 `0700`；JSON 縮排兩格、結尾換行；預設值欄位與非雙向工作的 `conflict`／`initialized` 沒有寫出。

### CFG-T03：不合法的設定檔內容一律拒絕

對應規格：[spec.md](spec.md) `CFG-02`

測試目標：

確認每一種違反規則都回傳 `ConfigError::Format` 且訊息含路徑，不修補資料。

#### Given

- 逐一寫入：無效 JSON、未知欄位、缺少 `jobs`、`version` 為 2、`version` 為 0、未知模式、未知衝突值、相對 `local`、空 `remote`、名稱不合法、名稱重複、相同 `local`＋`remote`、`oneway` 帶 `conflict`、`copy` 帶 `initialized`、`rclone_args` 含 `--dry-run`。

#### When

- 呼叫 `Config::load`。

#### Then

- 皆回傳 `ConfigError::Format`，訊息含設定檔路徑；版本較新時訊息提到較新的 rcjob；檔案內容不變。

### CFG-T04：設定檔無法讀取時回傳 I/O 錯誤

對應規格：[spec.md](spec.md) `CFG-01`

測試目標：

區分讀取錯誤與內容錯誤。

#### Given

- 設定檔路徑實際上是目錄。

#### When

- 呼叫 `Config::load`。

#### Then

- 回傳 `ConfigError::Io`，訊息含路徑。

### CFG-T05：儲存失敗時保留原檔

對應規格：[spec.md](spec.md) `CFG-03`

測試目標：

確認寫入失敗不破壞既有設定。

#### Given

- 既有設定檔，所在目錄改為唯讀。

#### When

- 呼叫 `save` 寫入不同內容。

#### Then

- 回傳錯誤，原檔內容不變，目錄中沒有暫存檔。

## 測試範圍：名稱、加入與選取

### CFG-T06：名稱規則

對應規格：[spec.md](spec.md) `CFG-04`

測試目標：

確認合法與不合法名稱的界線。

#### Given

- 合法：`work`、`a`、`My.Notes_2`、`2fa-backup`、64 個字元。不合法：空字串、65 個字元、`-x`、`.x`、`a b`、`a/b`、`123`、`List`、`rm`。

#### When

- 呼叫 `validate_name`。

#### Then

- 合法者通過；不合法者回傳 `ConfigError::Input`。

### CFG-T07：自動命名與去除重複

對應規格：[spec.md](spec.md) `CFG-04`

測試目標：

確認由目錄名稱產生的名稱合法且不重複。

#### Given

- 本機目錄 `/x/My Docs`、`/x/2024`、`/x/.hidden`、`/x/list`、`/`、長度 80 的目錄名；已存在名為 `notes`、`notes-2` 的工作。

#### When

- 呼叫 `unique_name`。

#### Then

- 依序得到 `My-Docs`、`job`、`hidden`、`job`、`job`、64 個字元的名稱；`/x/notes` 得到 `notes-3`；所有結果都通過 `validate_name`。

### CFG-T08：加入工作的檢查

對應規格：[spec.md](spec.md) `CFG-05`

測試目標：

確認重複與不合法的工作不會加入。

#### Given

- 已有工作 `work`（`/x/work` → `gdrive:work`）。

#### When

- 加入：同名工作、相同路徑與遠端、名稱不合法、`rclone_args` 含 `--resync`、`oneway` 帶 `conflict`；再加入同路徑不同遠端的工作。

#### Then

- 前五者回傳 `ConfigError::Input` 且清單不變；最後一個成功加在最後。

### CFG-T09：選取工作

對應規格：[spec.md](spec.md) `CFG-06`

測試目標：

確認選取順序與失敗訊息。

#### Given

- 工作 `work`（`/x/work` → `gdrive:a`）、`notes`（`/x/notes` → `gdrive:b`）、`notes-cloud`（`/x/notes` → `onedrive:b`）。

#### When

- 以 `2`、`work`、`~/work`（`home` 為 `/x`）、`./work`（`cwd` 為 `/x`）、`gdrive:b/`、`0`、`4`、`/x/notes`、`missing` 呼叫 `select`。

#### Then

- 前五者分別得到索引 1、0、0、0、1；`0` 與 `4` 回報編號超出範圍；`/x/notes` 回報不明確並列出 `notes`、`notes-cloud`；`missing` 回報找不到並提示 `rcjob list`。

## 測試範圍：路徑、遠端與參數

### CFG-T10：本機路徑與遠端整理

對應規格：[spec.md](spec.md) `CFG-07`

測試目標：

確認路徑正規化與遠端判斷。

#### Given

- 各種輸入：`~`、`~/a/../b/`、`a/./b`、`/a/b/..`、`/`、含空格的路徑、空字串、沒有 `home` 時的 `~/a`。

#### When

- 呼叫 `normalize_local`、`looks_like_remote`、`clean_remote`。

#### Then

- 路徑展開與正規化結果正確、保留空格；空字串與缺 `home` 回傳 `ConfigError::Input`；`gdrive:a`、`gdrive:` 判斷為遠端，`/a:b`、`./a:b`、`~/a:b`、`a/b:c` 不是；`gdrive:a/b//` 整理為 `gdrive:a/b`，`gdrive:` 與 `gdrive:/` 保持不變。

### CFG-T11：附加 rclone 參數的管理旗標

對應規格：[spec.md](spec.md) `CFG-08`

測試目標：

確認管理旗標被拒絕，其他參數保留。

#### Given

- 允許：`--exclude`、`*.tmp`、`--bwlimit=1M`、`-P`。拒絕：`--dry-run`、`-n`、`-i`、`--interactive`、`--resync`、`--resync-mode=newer`、`--conflict-resolve`、`--conflict-loser=delete`、`--conflict-suffix`、`--suffix-keep-extension`。

#### When

- 呼叫 `check_rclone_args`。

#### Then

- 允許者通過；每個拒絕者回傳 `ConfigError::Input`，訊息含該旗標。

### CFG-T12：顯示路徑與鎖檔路徑

對應規格：[spec.md](spec.md) `CFG-09`

測試目標：

確認 `~` 縮寫只套用在 home 之內。

#### Given

- `home` 為 `/Users/me`。

#### When

- 呼叫 `display_path` 與 `lock_path`。

#### Then

- `/Users/me` → `~`、`/Users/me/a b` → `~/a b`、`/Users/meow` 與沒有 `home` 時原樣；`/c/config.json` 的鎖檔為 `/c/config.json.lock`。

## 測試實作

### 案例追溯

| 案例 ID | 測試檔案與名稱 | 測試類型 | 執行類別 | 前置資料與失敗控制 | 實際呼叫 | 結果與副作用檢查 | 測試後清理 |
|---|---|---|---|---|---|---|---|
| CFG-T01 | `src/config/test.rs`／`config::test::load_missing_file_returns_empty_without_creating_it` | 單元 | 預設 | 暫存目錄 | `Config::load` | 空設定、未建立目錄 | 刪除暫存目錄 |
| CFG-T02 | `src/config/test.rs`／`config::test::save_writes_canonical_json_with_private_permissions` | 單元 | 預設 | 暫存目錄、合成設定 | `save`、`load` | 往返、權限、JSON 內容 | 刪除暫存目錄 |
| CFG-T03 | `src/config/test.rs`／`config::test::load_rejects_invalid_contents` | 單元 | 預設 | 逐一寫入不合法 JSON | `Config::load` | `Format`、訊息、檔案不變 | 刪除暫存目錄 |
| CFG-T04 | `src/config/test.rs`／`config::test::load_reports_read_errors` | 單元 | 預設 | 以目錄作為設定檔路徑 | `Config::load` | `Io`、訊息含路徑 | 刪除暫存目錄 |
| CFG-T05 | `src/config/test.rs`／`config::test::save_failure_leaves_original_file` | 單元 | 預設 | 唯讀目錄 | `save` | 錯誤、原檔不變、無暫存檔 | 恢復權限並刪除 |
| CFG-T06 | `src/config/test.rs`／`config::test::validate_name_enforces_rules` | 單元 | 預設 | 名稱清單 | `validate_name` | 通過或 `Input` | 無 |
| CFG-T07 | `src/config/test.rs`／`config::test::unique_name_derives_and_deduplicates` | 單元 | 預設 | 合成設定 | `unique_name` | 名稱結果與合法性 | 無 |
| CFG-T08 | `src/config/test.rs`／`config::test::add_rejects_duplicates_and_invalid_jobs` | 單元 | 預設 | 合成設定 | `Config::add` | `Input`、清單不變、成功加入 | 無 |
| CFG-T09 | `src/config/test.rs`／`config::test::select_resolves_number_name_path_and_remote`、`config::test::select_reports_out_of_range_ambiguous_and_missing` | 單元 | 預設 | 合成設定 | `Config::select` | 索引與錯誤訊息 | 無 |
| CFG-T10 | `src/config/test.rs`／`config::test::normalize_local_expands_and_cleans`、`config::test::remote_helpers_follow_rclone_syntax` | 單元 | 預設 | 字串輸入 | `normalize_local`、`looks_like_remote`、`clean_remote` | 結果與錯誤 | 無 |
| CFG-T11 | `src/config/test.rs`／`config::test::check_rclone_args_rejects_managed_flags` | 單元 | 預設 | 參數清單 | `check_rclone_args` | 通過或 `Input` | 無 |
| CFG-T12 | `src/config/test.rs`／`config::test::display_and_lock_paths` | 單元 | 預設 | 路徑 | `display_path`、`lock_path` | 字串結果 | 無 |

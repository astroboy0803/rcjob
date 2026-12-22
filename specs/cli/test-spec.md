# cli 測試規格

## 驗收原則

- 遵循 [SDD 規範](../../standards/sdd/standard.md) 與 [專案測試要求](../../standards/project/testing.md)。
- 單元測試以 `cli::run` 搭配合成 `Env`（`home`、`cwd` 指向暫存目錄）、假 `Backend`／假 `Rclone` 與記憶體輸出執行，不讀取程序環境變數、不呼叫真實 rclone。
- 尋找 rclone 的案例使用暫存目錄中的可執行假檔案作為 `PATH`。

`src/lib.rs` 僅宣告公開模組，沒有獨立執行行為；其餘模組行為由各自的測試規格驗證。

## 測試範圍：同步命令

### CLI-T01：同步全部工作並對應結束碼

對應規格：[spec.md](spec.md) `CLI-01`、`CLI-08`

測試目標：

確認不帶子命令與 `run` 等價，且摘要正確對應結束碼。

#### Given

- 設定兩個工作（本機目錄存在且非空）；假 rclone 版本 `rclone v1.76.1`。

#### When

- 執行 `rcjob`、`rcjob run -n -v`；再讓其中一個工作的 rclone 回傳 1 後執行 `rcjob`。

#### Then

- 前兩次結束碼 `0`，第二次每個呼叫帶 `--dry-run` 與 `-v`；第三次結束碼 `1`。

### CLI-T02：沒有工作時只印提示

對應規格：[spec.md](spec.md) `CLI-01`

測試目標：

確認沒有工作時不建立鎖檔、不尋找 rclone。

#### Given

- 不存在的設定檔，`PATH` 中沒有 rclone。

#### When

- 執行 `rcjob`。

#### Then

- 結束碼 `0`，印出 `No jobs yet. ...`；設定目錄與鎖檔都未建立；假 `Backend` 未被呼叫。

### CLI-T03：選取工作與去除重複

對應規格：[spec.md](spec.md) `CLI-01`

測試目標：

確認 JOB 參數依選取規則與順序執行，錯誤時不執行任何工作。

#### Given

- 工作 `a`、`b`、`c`。

#### When

- 執行 `rcjob run c a c`；再執行 `rcjob run missing`。

#### Then

- 第一次只依序執行 `c`、`a`；第二次結束碼 `2`、印出找不到的訊息，rclone 的 `run` 未被呼叫。

### CLI-T04：rclone 無法使用時以 3 結束

對應規格：[spec.md](spec.md) `CLI-06`、`CLI-08`

測試目標：

確認找不到 rclone 與 `version` 失敗都不執行任何工作。

#### Given

- 有工作的設定；`PATH` 為空目錄；另一次 `PATH` 中有 rclone 但假 `Rclone::version` 回傳錯誤。

#### When

- 執行 `rcjob`。

#### Then

- 皆以 `3` 結束，第一次印出 `rcjob: rclone not found; install it (brew install rclone) or set RCJOB_RCLONE`；沒有任何 `run` 呼叫。

### CLI-T05：中斷時以 130 結束

對應規格：[spec.md](spec.md) `CLI-01`、`CLI-08`

測試目標：

確認 `Summary.interrupted` 對應 `130`。

#### Given

- 兩個工作；假 rclone 在第一次執行後回報已中斷。

#### When

- 執行 `rcjob`。

#### Then

- 結束碼 `130`，第二個工作未執行。

## 測試範圍：管理命令

### CLI-T06：新增三種方向的工作

對應規格：[spec.md](spec.md) `CLI-02`

測試目標：

確認儲存內容、自動命名、提示訊息與警告。

#### Given

- 暫存 home 下含空格的本機目錄 `my docs`、`notes`、`pics`。

#### When

- 執行 `add "~/my docs" gdrive:Backup/docs/ --oneway`、`add ~/notes gdrive:notes --twoway --conflict newer --name n1`、`add ~/pics /Volumes/Backup/pics --copy -- --exclude "*.tmp"`。

#### Then

- 皆以 `0` 結束；設定依序為 `my-docs`（遠端去掉結尾 `/`）、`n1`（`conflict = newer`、`initialized = false`）、`pics`（`rclone_args = ["--exclude", "*.tmp"]`）；分別印出 `added ...` 與 `oneway`、`twoway` 的提示；第三個印出沒有 `name:` 前綴的警告。

### CLI-T07：新增時的輸入錯誤以 2 結束

對應規格：[spec.md](spec.md) `CLI-02`、`CLI-08`

測試目標：

確認每個檢查都阻止新增且設定不變。

#### Given

- 一個既有工作與一個存在的目錄。

#### When

- 逐一執行：沒有方向旗標、兩個方向旗標、`--conflict` 搭配 `--oneway`、遠端寫在前面、目錄不存在、本機路徑是檔案、空遠端、附加 `--dry-run`、不合法的 `--name`、重複名稱、重複的路徑與遠端。

#### Then

- 皆以 `2` 結束，設定檔內容不變；遠端寫在前面時訊息為 `rcjob: LOCAL comes first: ...`。

### CLI-T08：列出工作的文字與 JSON 格式

對應規格：[spec.md](spec.md) `CLI-03`

測試目標：

確認表格欄位、狀態欄與 JSON 契約。

#### Given

- `oneway`（帶 `rclone_args`）、未初始化 `twoway`（`conflict = newer`）、已初始化 `twoway` 三個工作；另一份沒有工作的設定。

#### When

- 執行 `list`、`ls --format json`；對空設定執行 `list` 與 `list --format json`。

#### Then

- 文字表格表頭為 `#  NAME  MODE  LOCAL  REMOTE  STATE` 對齊格式、行尾無空白，狀態欄分別為 `args: --exclude '*.tmp'`、`needs resync, conflict=newer`、`ready`，最後一行為 `config: ...`；JSON 欄位符合資料契約；空設定印出提示與 `{"config": ..., "jobs": []}`。

### CLI-T09：移除與重建基準

對應規格：[spec.md](spec.md) `CLI-04`、`CLI-05`

測試目標：

確認修改內容、訊息，以及 `reset` 只適用於雙向工作。

#### Given

- 已初始化 `twoway` 工作 `notes` 與 `oneway` 工作 `work`。

#### When

- 執行 `reset notes`、`reset work`、`remove notes`、`remove missing`。

#### Then

- `reset notes` 以 `0` 結束且 `initialized` 變為 `false`；`reset work` 以 `2` 結束並印出 `... reset only applies to twoway jobs.`；`remove notes` 印出 `removed ...`、`No files were changed on either side.` 與 bisync 狀態說明，清單只剩 `work`；`remove missing` 以 `2` 結束。

## 測試範圍：位置、鎖與錯誤

### CLI-T10：設定檔與 rclone 位置的決定順序

對應規格：[spec.md](spec.md) `CLI-06`

測試目標：

確認每一層優先順序與失敗訊息。

#### Given

- 合成 `Env`，逐步提供 `HOME`、`XDG_CONFIG_HOME`（含相對路徑的情況）、`RCJOB_CONFIG`、`--config`（相對路徑）；`PATH` 中有兩個目錄各含 `rclone`，另有不可執行的同名檔案；`RCJOB_RCLONE` 與 `--rclone` 分別為名稱與路徑。

#### When

- 執行 `list --format json` 檢查 `config` 欄位；執行 `rcjob` 檢查假 `Backend` 收到的程式路徑；`HOME` 等全部缺少時執行 `list`。

#### Then

- 設定檔與 rclone 位置都依 `CLI-06` 的順序決定，相對路徑以 `cwd` 為基準，跳過不可執行與相對的 `XDG_CONFIG_HOME`；全部缺少時以 `1` 結束並印出 `rcjob: cannot determine the config location; set RCJOB_CONFIG or HOME`。

### CLI-T11：鎖被占用時立即以 4 結束

對應規格：[spec.md](spec.md) `CLI-07`

測試目標：

確認修改與同步命令都受鎖保護，`list` 不受影響。

#### Given

- 有工作的設定；測試先以 `FileLock::try_acquire` 持有 `config.json.lock`。

#### When

- 執行 `rcjob`、`add`、`remove`、`reset`、`list`。

#### Then

- 前四者以 `4` 結束並印出 `rcjob: another rcjob is running (lock: ...)`，設定不變、rclone 未執行；`list` 以 `0` 結束。

### CLI-T12：設定檔錯誤以 5 結束，儲存與鎖檔錯誤以 1 結束

對應規格：[spec.md](spec.md) `CLI-08`

測試目標：

確認錯誤分類對應的結束碼。

#### Given

- 內容不合法的設定檔；設定檔所在目錄唯讀但鎖檔已存在；設定檔父路徑為一般檔案（無法建立鎖檔）。

#### When

- 分別執行 `list`、在唯讀目錄執行 `add`、以 `--config` 指向一般檔案之下的路徑執行 `add`。

#### Then

- 不合法設定以 `5` 結束且訊息含路徑；唯讀目錄的 `add` 以 `1` 結束；無法建立鎖檔以 `1` 結束。

### CLI-T13：說明、版本與解析錯誤

對應規格：[spec.md](spec.md) `CLI-09`、`CLI-08`

測試目標：

確認說明與版本不觸碰設定，解析錯誤以 2 結束。

#### Given

- `cwd` 與 `home` 指向空的暫存目錄。

#### When

- 執行 `--help`、`add --help`、`--version`、`-V`、`frobnicate --x`、`list --format yaml`、`notes`（不是子命令）、`-n list`；另以 `--config <路徑> list` 與 `list --config <路徑>` 執行。

#### Then

- 說明與版本以 `0` 結束並印在標準輸出（版本為 `rcjob <套件版本>`）；解析錯誤與 `notes` 以 `2` 結束並印在標準錯誤；`-n list` 以 `2` 結束並印出 `rcjob: --dry-run, --verbose and --force go after the subcommand, ...`；`--config` 寫在子命令前後都以 `0` 結束；暫存目錄中沒有建立任何檔案。

### CLI-T14：程式入口以結束碼回傳結果

對應規格：[spec.md](spec.md) `CLI-09`、[實作設計](spec.md#關鍵檔案與模組)

測試目標：

確認 binary 入口把 `cli::run` 的結束碼原樣傳回。

#### Given

- 假 `Backend` 與合成 `Env`。

#### When

- 透過 `run_main_with` 執行 `--version` 與不存在的子命令。

#### Then

- 分別回傳 `0` 與 `2`。

## 測試實作

### 共用測試前後處理

#### 暫存 home 與假 Backend

適用案例：

- CLI-T01–CLI-T14

執行時機：

- 每個案例開始前。

測試前準備（Setup）：

- 建立唯一暫存目錄作為 `home` 與 `cwd`，`Env` 只含測試需要的值；`PATH` 指向含可執行假 `rclone` 檔案的暫存目錄；假 `Backend` 記錄收到的程式路徑並回傳可設定結果的假 `Rclone`。

測試後處理（Teardown）：

- 恢復被改為唯讀的目錄權限，刪除暫存目錄。

### 案例追溯

| 案例 ID | 測試檔案與名稱 | 測試類型 | 執行類別 | 前置資料與失敗控制 | 實際呼叫 | 結果與副作用檢查 | 測試後清理 |
|---|---|---|---|---|---|---|---|
| CLI-T01 | `src/cli/test.rs`／`cli::test::run_executes_all_jobs_and_maps_summary_to_exit_code` | 單元 | 預設 | 兩個工作、指定結束碼 | `cli::run` | 結束碼、參數 | 刪除暫存目錄 |
| CLI-T02 | `src/cli/test.rs`／`cli::test::run_without_jobs_prints_hint_and_skips_rclone` | 單元 | 預設 | 無設定檔、無 rclone | `cli::run` | 輸出、未建立檔案、Backend 未呼叫 | 刪除暫存目錄 |
| CLI-T03 | `src/cli/test.rs`／`cli::test::run_selects_and_deduplicates_jobs` | 單元 | 預設 | 三個工作 | `cli::run` | 執行順序、錯誤碼 | 刪除暫存目錄 |
| CLI-T04 | `src/cli/test.rs`／`cli::test::run_reports_missing_or_broken_rclone_with_code_3` | 單元 | 預設 | 空 `PATH`、`version` 錯誤 | `cli::run` | 結束碼 3、零 `run` | 刪除暫存目錄 |
| CLI-T05 | `src/cli/test.rs`／`cli::test::interrupted_run_exits_with_130` | 單元 | 預設 | 假中斷 | `cli::run` | 結束碼 130 | 刪除暫存目錄 |
| CLI-T06 | `src/cli/test.rs`／`cli::test::add_saves_jobs_and_prints_mode_notes` | 單元 | 預設 | 暫存目錄 | `cli::run add` | 設定內容、輸出 | 刪除暫存目錄 |
| CLI-T07 | `src/cli/test.rs`／`cli::test::add_rejects_invalid_input_with_code_2` | 單元 | 預設 | 各種錯誤輸入 | `cli::run add` | 結束碼 2、設定不變 | 刪除暫存目錄 |
| CLI-T08 | `src/cli/test.rs`／`cli::test::list_prints_aligned_table_and_json` | 單元 | 預設 | 合成設定 | `cli::run list` | 表格、JSON | 刪除暫存目錄 |
| CLI-T09 | `src/cli/test.rs`／`cli::test::remove_and_reset_update_the_config` | 單元 | 預設 | 合成設定 | `cli::run remove/reset` | 設定內容、訊息、結束碼 | 刪除暫存目錄 |
| CLI-T10 | `src/cli/test.rs`／`cli::test::config_and_rclone_locations_follow_precedence` | 單元 | 預設 | 合成 `Env` 與 `PATH` | `cli::run` | 設定路徑、程式路徑、錯誤 | 刪除暫存目錄 |
| CLI-T11 | `src/cli/test.rs`／`cli::test::commands_fail_fast_when_locked` | 單元 | 預設 | 預先持有鎖 | `cli::run` | 結束碼 4、設定不變 | 刪除暫存目錄 |
| CLI-T12 | `src/cli/test.rs`／`cli::test::config_and_io_errors_map_to_exit_codes` | 單元 | 預設 | 不合法設定、唯讀目錄、檔案擋住路徑 | `cli::run` | 結束碼 5、1 | 恢復權限並刪除 |
| CLI-T13 | `src/cli/test.rs`／`cli::test::help_version_and_parse_errors`、`cli::test::global_flags_go_anywhere_and_run_flags_need_run` | 單元 | 預設 | 空暫存目錄 | `cli::run` | 結束碼、輸出位置、無檔案 | 刪除暫存目錄 |
| CLI-T14 | `src/main/test.rs`／`test::main_returns_cli_exit_codes` | 單元 | 預設 | 假 Backend | `run_main_with` | 結束碼 | 無 |

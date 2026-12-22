# atomic_file 測試規格

## 驗收原則

- 遵循 [SDD 規範](../../../standards/sdd/standard.md) 與 [專案測試要求](../../../standards/project/testing.md)。
- 只使用暫存目錄。

`src/tools/mod.rs` 僅宣告工具模組，沒有獨立執行行為；工具行為由各自的案例驗證。

## 測試範圍：原子寫檔

### AF-T01：原子寫入建立 `0600` 檔案且覆蓋不留殘檔

對應規格：[spec.md](spec.md) `AF-01`

測試目標：

確認覆蓋寫入後內容與權限正確且沒有暫存檔。

#### Given

- 暫存目錄，目標位於尚不存在的子目錄。

#### When

- 呼叫 `write_atomic_0600` 兩次寫入不同內容。

#### Then

- 目標內容為第二次的位元組、權限 `0600`，目錄中只有目標檔。

### AF-T02：失敗時不留暫存檔且回報錯誤

對應規格：[spec.md](spec.md) `AF-01`

測試目標：

確認父目錄建立失敗、改名失敗與暫存檔名用盡時的處理。

#### Given

- 一個一般檔案擋住父目錄路徑；一個既有目錄作為目標；預先占用全部候選暫存檔名。

#### When

- 分別呼叫 `write_atomic_0600`。

#### Then

- 皆回傳錯誤，目錄中沒有殘留 `.tmp` 檔；檔名用盡時錯誤種類為 `AlreadyExists` 且目標未建立。

### AF-T03：沒有父目錄部分時寫在目前目錄

對應規格：[spec.md](spec.md) `AF-01`

測試目標：

確認相對檔名寫入目前目錄。

#### Given

- 只有檔名的相對路徑。

#### When

- 呼叫 `write_atomic_0600`。

#### Then

- 目前目錄出現該檔案且內容正確。

## 測試實作

### 案例追溯

| 案例 ID | 測試檔案與名稱 | 測試類型 | 執行類別 | 前置資料與失敗控制 | 實際呼叫 | 結果與副作用檢查 | 測試後清理 |
|---|---|---|---|---|---|---|---|
| AF-T01 | `src/tools/atomic_file/test.rs`／`tools::atomic_file::test::write_atomic_0600_replaces_and_sets_mode` | 單元 | 預設 | 暫存目錄 | `write_atomic_0600` 兩次 | 內容、`0600`、無殘檔 | 刪除暫存目錄 |
| AF-T02 | `src/tools/atomic_file/test.rs`／`tools::atomic_file::test::reports_parent_and_rename_failures_without_leaving_temporary_files`、`tools::atomic_file::test::retries_name_collisions_and_stops_after_bounded_attempts` | 單元 | 預設 | 檔案擋住父目錄、目錄作為目標、預先占用暫存檔名 | `write_atomic_0600` | 錯誤種類、無 `.tmp` 殘檔、目標未建立 | 刪除暫存目錄 |
| AF-T03 | `src/tools/atomic_file/test.rs`／`tools::atomic_file::test::writes_in_current_directory_when_destination_has_no_parent_component` | 單元 | 預設 | 唯一檔名 | `write_atomic_0600` | 目前目錄的檔案內容 | 刪除檔案 |

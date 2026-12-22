# file_lock 測試規格

## 驗收原則

- 遵循 [SDD 規範](../../../standards/sdd/standard.md) 與 [專案測試要求](../../../standards/project/testing.md)。
- 只使用暫存目錄。

## 測試範圍：獨佔鎖

### FL-T01：第二個持有者立即得到 Busy，釋放後可再取得

對應規格：[spec.md](spec.md) `FL-01`

測試目標：

確認互斥、非阻塞與釋放。

#### Given

- 暫存目錄中尚不存在的子目錄與鎖檔路徑。

#### When

- 取得鎖後再次取得；丟棄第一個鎖後再取得。

#### Then

- 第一次成功並以 `0700` 建立目錄、鎖檔權限 `0600`；第二次立即回傳 `Busy`；釋放後再取得成功，且鎖檔仍存在。

### FL-T02：無法建立鎖檔時回報 I/O 錯誤

對應規格：[spec.md](spec.md) `FL-01`

測試目標：

確認 I/O 錯誤與占用分開回報。

#### Given

- 一個一般檔案擋住父目錄路徑。

#### When

- 呼叫 `try_acquire`。

#### Then

- 回傳 `LockError::Io`。

## 測試實作

### 案例追溯

| 案例 ID | 測試檔案與名稱 | 測試類型 | 執行類別 | 前置資料與失敗控制 | 實際呼叫 | 結果與副作用檢查 | 測試後清理 |
|---|---|---|---|---|---|---|---|
| FL-T01 | `src/tools/file_lock/test.rs`／`tools::file_lock::test::second_holder_is_busy_until_release` | 單元 | 預設 | 暫存目錄 | `try_acquire` 三次 | `Busy`、權限、釋放後成功、鎖檔保留 | 刪除暫存目錄 |
| FL-T02 | `src/tools/file_lock/test.rs`／`tools::file_lock::test::reports_io_error_when_parent_is_a_file` | 單元 | 預設 | 一般檔案擋住父目錄 | `try_acquire` | `LockError::Io` | 刪除暫存目錄 |

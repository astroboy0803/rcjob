# atomic_file 規格

## 摘要

提供原子寫檔輔助函式（同目錄暫存檔寫入 → `0600` 權限 → `sync_all` → `rename`），用於寫入 rcjob 設定檔，避免中途崩潰留下半寫入的檔案或寬鬆權限。

## 職責與邊界

本目標負責：

- 必要時建立父目錄。
- 建立同目錄不重複的暫存檔，以 `0600` 權限寫入完整位元組並 `sync_all` 後原子 `rename` 覆蓋目標路徑。
- 寫入失敗時清理暫存檔，不破壞原目標檔案。

本目標不負責：

- 跨程序互斥（由 [file_lock](../file_lock/spec.md) 負責）。
- 父目錄權限（由呼叫端決定，例如 [config](../../config/spec.md#cfg-03原子儲存) 以 `0700` 建立設定目錄）。

## 引用方式

| 項目 | 內容 |
|---|---|
| 封裝形式 | library 模組 `rcjob::tools::atomic_file` |
| 加入方式 | `src/tools/mod.rs` 宣告 `pub mod atomic_file;` |
| 引用方式 | `write_atomic_0600(path, bytes)`，範例見 [examples.md](examples.md) |

## 公開介面

### `write_atomic_0600(path: &Path, bytes: &[u8]) -> io::Result<()>`

以 `0600` 權限原子寫入檔案。

對應規格：`AF-01`

## 行為規格

### 公開行為

#### AF-01：原子寫入與 `0600` 權限

行為規則：

- 父目錄不存在時建立；目標沒有父目錄部分時使用目前目錄。
- 於目標同目錄建立不重複的暫存檔（最多嘗試 128 個名稱），權限 `0600`，寫入完整資料並 `sync_all` 後 `rename` 至目標路徑，再嘗試同步父目錄。

失敗或禁止行為：

- 寫入、同步或改名失敗時刪除暫存檔並回傳 `io::Error`，原目標檔保持原狀。
- 無法取得不重複的暫存檔名時回傳 `AlreadyExists`。

## 實作設計

### 實作位置與執行平台

| 項目 | 內容 |
|---|---|
| 程式位置 | `src/tools/atomic_file.rs`（單元測試位於 `src/tools/atomic_file/test.rs`）；`src/tools/mod.rs` 為模組宣告 |
| 執行平台與必要能力 | Unix 檔案權限 |

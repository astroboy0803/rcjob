# atomic_file 使用範例

## 使用原則

- `<path>` 為示意路徑；呼叫端負責決定父目錄權限。

## 原子寫檔

### 寫入設定檔

說明：

以 `0600` 權限寫入完整內容，寫到一半中斷也不會留下殘缺檔案。

規格依據：

- `AF-01`

前置條件：

- 呼叫端可寫入目標所在目錄。

操作方式：

```rust
rcjob::tools::atomic_file::write_atomic_0600(Path::new("<path>/config.json"), bytes)?;
```

預期結果：

- `config.json` 內容為 `bytes`，權限 `0600`，目錄中沒有殘留的 `.tmp` 檔。

# file_lock 使用範例

## 使用原則

- `<config-dir>` 為示意目錄。

## 取得單實例鎖

### 修改設定前上鎖

說明：

避免兩個 rcjob 同時修改設定檔或同時同步。

規格依據：

- `FL-01`

前置條件：

- 可寫入 `<config-dir>`。

操作方式：

```rust
use rcjob::tools::file_lock::{FileLock, LockError};
let _guard = match FileLock::try_acquire(Path::new("<config-dir>/config.json.lock")) {
    Ok(lock) => lock,
    Err(LockError::Busy) => return Err("another rcjob is running".into()),
    Err(LockError::Io(e)) => return Err(e.into()),
};
// 修改設定；_guard 離開範圍時釋放
```

預期結果：

- 另一個程序同時呼叫時得到 `LockError::Busy`。
